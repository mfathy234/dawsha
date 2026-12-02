/**
 * What git says a session changed, for the In this chat tab. An agent often changes files where its log cannot
 * show it: a script it wrote (python fix.py), a generator (dotnet ef migrations add, npm init), inline code
 * (python - <<EOF). Git sees all of them. This asks git about the repos the session worked in, and keeps only
 * what is certainly the session's:
 *
 * - commits made within a few minutes of a `git commit` the session ran, in that repo;
 * - uncommitted changes to files written after the session's first logged moment.
 *
 * Git runs off the main thread with a timeout, at most every GIT_TTL_MS per repo, and never with a shell.
 */
import { execFile } from 'node:child_process'
import { stat } from 'node:fs/promises'
import { dirname, isAbsolute, join } from 'node:path'
import type { FileTouch, GitChange, SessionActivity } from '../shared/chatInventory'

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

export interface GitResult {
  changes: GitChange[]
  /** Changes whenever the changes do, for the tab's version. */
  signature: string
}

const NONE: GitResult = { changes: [], signature: '' }

/** Folder → the repo it is in (null: none), so a repeated poll does not walk the disk again. */
const roots = new Map<string, string | null>()
const cache = new Map<string, { at: number; result: Promise<GitChange[]> }>()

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
    execFile('git', ['-C', root, ...args], { timeout: GIT_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024, windowsHide: true }, (error, stdout) => resolve(error ? null : stdout))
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

async function repoChanges(root: string, startedAt: number, commitTimes: number[]): Promise<GitChange[]> {
  const out: GitChange[] = []
  if (commitTimes.length > 0) {
    const since = new Date(Math.min(...commitTimes) - COMMIT_BEFORE_MS).toISOString()
    const until = new Date(Math.max(...commitTimes) + COMMIT_AFTER_MS).toISOString()
    const log = await git(root, ['log', `--since=${since}`, `--until=${until}`, '--format=%x1e%ct', '--name-status', '--no-merges', '-n', '200'])
    for (const commit of parseLog(log ?? '')) {
      if (!commitTimes.some((at) => commit.at >= at - COMMIT_BEFORE_MS && commit.at <= at + COMMIT_AFTER_MS)) continue
      for (const change of commit.changes) out.push({ path: join(root, change.path), kind: change.kind })
    }
  }
  const status = await git(root, ['status', '--porcelain=v1', '-z', '--untracked-files=all'])
  for (const change of parseStatus(status ?? '').slice(0, MAX_CHANGES)) {
    const path = join(root, change.path)
    try {
      // Changed since the session started; older changes in the working tree are someone else's.
      if ((await stat(path)).mtimeMs >= startedAt - MTIME_SLACK_MS) out.push({ path, kind: change.kind })
    } catch {
      continue
    }
  }
  return out
}

/** The repos to ask: where the session committed first, then where it edited files, then where it ran commands. */
async function reposOf(activity: SessionActivity, files: readonly FileTouch[]): Promise<{ root: string; commits: number[] }[]> {
  const commitFolders = activity.commits.map((commit) => commit.cwd)
  const edited = files.filter((file) => file.edits > 0 && isAbsolute(file.path)).map((file) => dirname(file.path))
  const folders = [...commitFolders, ...edited, ...[...activity.folders].reverse()].filter((folder) => isAbsolute(folder))
  const repos = new Map<string, number[]>()
  for (const folder of [...new Set(folders)].slice(0, 60)) {
    const root = await repoRoot(folder)
    if (root === null || (!repos.has(root) && repos.size >= MAX_REPOS)) continue
    if (!repos.has(root)) repos.set(root, [])
  }
  for (const commit of activity.commits) {
    const root = isAbsolute(commit.cwd) ? await repoRoot(commit.cwd) : null
    if (root !== null) repos.get(root)?.push(commit.at)
  }
  return [...repos].map(([root, commits]) => ({ root, commits }))
}

/** What git says the session changed. Never throws: a repo git cannot read gives nothing. */
export async function gitChanges(activity: SessionActivity, files: readonly FileTouch[], now = Date.now()): Promise<GitResult> {
  if (activity.startedAt <= 0) return NONE
  try {
    const repos = await reposOf(activity, files)
    const lists = await Promise.all(repos.map(({ root, commits }) => {
      const key = `${root}\0${activity.startedAt}\0${commits.join(',')}`
      const hit = cache.get(key)
      if (hit && now - hit.at < GIT_TTL_MS) return hit.result
      const result = repoChanges(root, activity.startedAt, commits).catch(() => [])
      cache.set(key, { at: now, result })
      return result
    }))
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

/** Forgets cached git answers; for tests. */
export function resetGitCache(): void {
  cache.clear()
  roots.clear()
}
