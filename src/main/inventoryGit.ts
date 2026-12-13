/**
 * What git says a session changed, for the In this chat tab. An agent often changes files where its log cannot
 * show it: a script it wrote (python fix.py), a generator (dotnet ef migrations add, npm init), inline code
 * (python - <<EOF). Git sees all of them. This asks git about the repos the session worked in, and keeps only
 * what is certainly the session's:
 *
 * - the commits the session made: by the sha Claude Code recorded for the call, or, when the log names none
 *   (Codex, older versions), the commits made within a few minutes of a `git commit` the session ran in that repo;
 * - uncommitted changes to files written while one of the session's shell commands ran. A file the person or
 *   another tool changes between commands is not the session's.
 *
 * Git runs off the main thread with a timeout, at most every GIT_TTL_MS per repo, and never with a shell.
 */
import { execFile } from 'node:child_process'
import { stat } from 'node:fs/promises'
import { dirname, isAbsolute, join } from 'node:path'
import type { ChatInventory, CommandWindow, FileTouch, GitChange, PullEntry, SessionActivity, SessionCommit } from '../shared/chatInventory'
import { INVENTORY_MAX_PULLS, mergePullLists, pullCommand, pullObservations, touchPull } from '../shared/inventoryPulls'

const GIT_TTL_MS = 10_000
const GIT_TIMEOUT_MS = 8_000
const MAX_REPOS = 6
const MAX_CHANGES = 2000
/**
 * A commit counts as the session's when it lands just after a `git commit` the session ran: the log stamps the
 * call as it is made, and hooks or a slow disk can hold the commit back for a while, never long before.
 */
const COMMIT_BEFORE_MS = 30_000
const COMMIT_AFTER_MS = 3 * 60_000
/** Allows for a log time a little behind the file's own. */
const MTIME_SLACK_MS = 2_000
const ROOT_CACHE_MAX = 500
const SHA_CACHE_MAX = 500

export interface GitResult {
  changes: GitChange[]
  /** Changes whenever the changes do, for the tab's version. */
  signature: string
}

const NONE: GitResult = { changes: [], signature: '' }

/** Folder → the repo it is in (null: none), so a repeated poll does not walk the disk again. */
const roots = new Map<string, string | null>()
/** Status per repo, and commit windows, for GIT_TTL_MS. */
const cache = new Map<string, { at: number; result: Promise<unknown> }>()
/** A commit's files never change: kept until the cache is full. */
const shaCache = new Map<string, Promise<GitChange[]>>()

interface StatusEntry extends GitChange {
  mtime: number
}

const slashes = (path: string): string => path.replace(/\\/g, '/')

async function exists(path: string): Promise<boolean> {
  try {
    await stat(path)
    return true
  } catch {
    return false
  }
}

/** The repo a folder belongs to: the nearest folder up from it that holds a .git (a folder, or a file for a worktree). */
export async function repoRoot(folder: string): Promise<string | null> {
  const seen: string[] = []
  let current = folder
  let found: string | null = null
  for (let depth = 0; depth < 40; depth += 1) {
    const cached = roots.get(current)
    if (cached !== undefined) {
      found = cached
      break
    }
    seen.push(current)
    if (await exists(join(current, '.git'))) {
      found = current
      break
    }
    const parent = dirname(current)
    if (parent === current) break
    current = parent
  }
  for (const path of seen) roots.set(path, found)
  while (roots.size > ROOT_CACHE_MAX) {
    const oldest = roots.keys().next().value
    if (oldest === undefined) break
    roots.delete(oldest)
  }
  return found
}

function git(root: string, args: string[]): Promise<string | null> {
  return new Promise((resolve) => {
    // A poll must never take .git/index.lock: `git status` refreshes the index when it may, and the agent's own
    // `git add` or `git commit` at that moment would fail with "index.lock exists".
    execFile('git', ['--no-optional-locks', '-C', root, ...args], { timeout: GIT_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024, windowsHide: true }, (error, stdout) => resolve(error ? null : stdout))
  })
}

/** `git status --porcelain=v1 -z` entries: XY, a space, the path; a rename or copy is followed by its old path. */
export function parseStatus(output: string): GitChange[] {
  const parts = output.split('\0')
  const out: GitChange[] = []
  for (let index = 0; index < parts.length; index += 1) {
    const entry = parts[index]
    if (entry.length < 4) continue
    const code = entry.slice(0, 2)
    const path = entry.slice(3)
    if (code[0] === 'R' || code[0] === 'C') index += 1
    if (code.includes('D')) continue
    out.push({ path, kind: code === '??' || code[0] === 'A' || code[0] === 'R' || code[0] === 'C' ? 'create' : 'edit' })
  }
  return out
}

/** `git log --format=%x1e%ct --name-status`: each commit's time, then its changed files. */
export function parseLog(output: string): { at: number; changes: GitChange[] }[] {
  return output.split('\x1e').flatMap((block) => {
    const lines = block.split('\n').map((line) => line.trim()).filter(Boolean)
    const seconds = Number(lines[0])
    if (!Number.isFinite(seconds)) return []
    const changes = lines.slice(1).flatMap((line): GitChange[] => {
      const [code, ...rest] = line.split('\t')
      const path = rest[rest.length - 1]
      if (!path || code.startsWith('D')) return []
      return [{ path, kind: code.startsWith('A') || code.startsWith('C') || code.startsWith('R') ? 'create' : 'edit' }]
    })
    return [{ at: seconds * 1000, changes }]
  })
}

function cached<T>(key: string, now: number, load: () => Promise<T>): Promise<T> {
  const hit = cache.get(key)
  if (hit && now - hit.at < GIT_TTL_MS) return hit.result as Promise<T>
  const result = load()
  cache.set(key, { at: now, result })
  for (const [old, entry] of cache) if (now - entry.at >= GIT_TTL_MS) cache.delete(old)
  return result
}

/** The files of one commit, by its sha. `--root` lists a first commit's files too. */
function commitFiles(root: string, sha: string): Promise<GitChange[]> {
  const key = `${root}\0${sha}`
  const hit = shaCache.get(key)
  if (hit) return hit
  const result = git(root, ['show', '--no-color', '--format=%x1e%ct', '--name-status', '-M', '--root', sha, '--']).then((out) =>
    out === null ? [] : parseLog(out).flatMap((commit) => commit.changes.map((change) => ({ path: join(root, change.path), kind: change.kind })))
  )
  shaCache.set(key, result)
  // A failed lookup (a sha from another repo) is not kept, so a later poll can try again.
  void result.then((changes) => changes.length === 0 && shaCache.delete(key))
  while (shaCache.size > SHA_CACHE_MAX) {
    const oldest = shaCache.keys().next().value
    if (oldest === undefined) break
    shaCache.delete(oldest)
  }
  return result
}

/** Commits made just after a `git commit` the session ran, for the commits whose sha the log does not give. */
async function commitsNear(root: string, times: readonly number[]): Promise<GitChange[]> {
  const since = new Date(Math.min(...times) - COMMIT_BEFORE_MS).toISOString()
  const until = new Date(Math.max(...times) + COMMIT_AFTER_MS).toISOString()
  const log = await git(root, ['log', `--since=${since}`, `--until=${until}`, '--format=%x1e%ct', '--name-status', '--no-merges', '-n', '200'])
  return parseLog(log ?? '')
    .filter((commit) => times.some((at) => commit.at >= at - COMMIT_BEFORE_MS && commit.at <= at + COMMIT_AFTER_MS))
    .flatMap((commit) => commit.changes.map((change) => ({ path: join(root, change.path), kind: change.kind })))
}

/** Uncommitted changes in a repo, each with when its file was last written. */
async function statusOf(root: string): Promise<StatusEntry[]> {
  const status = await git(root, ['status', '--porcelain=v1', '-z', '--untracked-files=all'])
  const out: StatusEntry[] = []
  for (const change of parseStatus(status ?? '').slice(0, MAX_CHANGES)) {
    const path = join(root, change.path)
    try {
      out.push({ path, kind: change.kind, mtime: (await stat(path)).mtimeMs })
    } catch {
      continue
    }
  }
  return out
}

/** Whether a file written at `mtime` was written while one of the session's commands ran. */
export function writtenDuring(mtime: number, runs: readonly CommandWindow[], now: number): boolean {
  return runs.some((run) => mtime >= run.from - MTIME_SLACK_MS && mtime <= (run.to === 0 ? now : run.to) + MTIME_SLACK_MS)
}

async function repoChanges(root: string, commits: readonly SessionCommit[], runs: readonly CommandWindow[], now: number): Promise<GitChange[]> {
  const shas = [...new Set(commits.filter((commit) => commit.sha !== '').map((commit) => commit.sha))]
  const times = commits.filter((commit) => commit.sha === '').map((commit) => commit.at)
  const [exact, near, status] = await Promise.all([
    Promise.all(shas.map((sha) => commitFiles(root, sha))),
    times.length === 0 ? [] : cached(`log\0${root}\0${times.join(',')}`, now, () => commitsNear(root, times)),
    runs.length === 0 ? [] : cached(`status\0${root}`, now, () => statusOf(root))
  ])
  const written = status.filter((entry) => writtenDuring(entry.mtime, runs, now)).map(({ path, kind }) => ({ path, kind }))
  return [...exact.flat(), ...near, ...written]
}

/** The repos to ask: where the session committed first, then where it edited files, then where it ran commands. */
async function reposOf(activity: SessionActivity, files: readonly FileTouch[]): Promise<{ root: string; commits: SessionCommit[] }[]> {
  const commitFolders = activity.commits.map((commit) => commit.cwd)
  const edited = files.filter((file) => file.edits > 0 && isAbsolute(file.path)).map((file) => dirname(file.path))
  const folders = [...commitFolders, ...edited, ...[...activity.folders].reverse()].filter((folder) => isAbsolute(folder))
  const repos = new Map<string, SessionCommit[]>()
  for (const folder of [...new Set(folders)].slice(0, 60)) {
    const root = await repoRoot(folder)
    if (root === null || (!repos.has(root) && repos.size >= MAX_REPOS)) continue
    if (!repos.has(root)) repos.set(root, [])
  }
  for (const commit of activity.commits) {
    const root = isAbsolute(commit.cwd) ? await repoRoot(commit.cwd) : null
    if (root !== null) repos.get(root)?.push(commit)
  }
  return [...repos].map(([root, commits]) => ({ root, commits }))
}

/** What git says the session changed. Never throws: a repo git cannot read gives nothing. */
export async function gitChanges(activity: SessionActivity, files: readonly FileTouch[], now = Date.now()): Promise<GitResult> {
  if (activity.startedAt <= 0) return NONE
  try {
    const repos = await reposOf(activity, files)
    const lists = await Promise.all(repos.map(({ root, commits }) => repoChanges(root, commits, activity.runs, now).catch((): GitChange[] => [])))
    // One entry per file; a create wins over an edit of the same file.
    const byPath = new Map<string, GitChange>()
    for (const change of lists.flat()) {
      const path = slashes(change.path)
      const old = byPath.get(path)
      if (!old || change.kind === 'create') byPath.set(path, { path, kind: change.kind })
    }
    const changes = [...byPath.values()].sort((a, b) => (a.path < b.path ? -1 : 1)).slice(0, MAX_CHANGES)
    return { changes, signature: signatureOf(changes) }
  } catch {
    return NONE
  }
}

function signatureOf(changes: readonly GitChange[]): string {
  let hash = 0
  for (const change of changes) for (const char of `${change.kind}${change.path}`) hash = (hash * 31 + char.charCodeAt(0)) | 0
  return `${changes.length}:${hash >>> 0}`
}

/** The pull requests one sub-agent transcript showed, before they are resolved. */
export type SubPulls = Pick<ChatInventory, 'pulls' | 'unresolvedPulls'>

/** Resolve only explicit PR commands against the remote of the folder where they ran. No network calls. */
export async function resolveInventoryPulls(inventory: ChatInventory, now = Date.now(), others: readonly SubPulls[] = []): Promise<PullEntry[]> {
  const all = [inventory, ...others]
  const pending = all.flatMap(source => source.unresolvedPulls || [])
  const known = others.length === 0 ? inventory.pulls : mergePullLists(all.map(source => source.pulls))
  if (pending.length === 0) return known
  const folders = [...new Set(pending.map(item => item.cwd).filter(folder => isAbsolute(folder)))].slice(0, MAX_REPOS)
  const remotes = new Map(await Promise.all(folders.map(async folder => {
    const remote = await cached('pull-remote:' + folder, now, () => git(folder, ['remote', 'get-url', 'origin']))
    return [folder, remote?.trim() || ''] as const
  })))
  const pulls = new Map(known.map(pull => [pull.key, pull]))
  for (const item of pending) {
    const remote = remotes.get(item.cwd)
    if (!remote || !item.call.command) continue
    const call = pullCommand(item.call.command, item.call.at, remote)
    if (!call) continue
    for (const step of pullObservations(call, item.text, [...pulls.values()])) {
      const key = step.ref.url.toLowerCase()
      pulls.set(key, touchPull(pulls.get(key), step.ref, step.action, step.title, call.at, item.failed))
    }
  }
  return [...pulls.values()].sort((a, b) => b.lastAt - a.lastAt).slice(0, INVENTORY_MAX_PULLS)
}

/** Forgets cached git answers; for tests. */
export function resetGitCache(): void {
  cache.clear()
  shaCache.clear()
  roots.clear()
}
