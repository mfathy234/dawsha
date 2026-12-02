import { existsSync } from 'node:fs'
import { stat } from 'node:fs/promises'
import { samePath, type CleanupCandidate, type ListedWorktree } from '../shared/worktreeCleanup'
import { canonicalPathSync } from './canonicalPath'
import { git } from './gitCommit'
import { folderSize } from './folderSize'
import { ignoredData } from './worktreeSafeRemove'

const FETCH_MS = 90_000

/** Whether two paths name the same folder, comparing the real paths too so a symlinked or 8.3 spelling still matches. */
export const sameFolder = (a: string, b: string): boolean => samePath(a, b) || samePath(canonicalPathSync(a), canonicalPathSync(b))

const refExists = async (main: string, ref: string): Promise<boolean> => (await git(main, ['rev-parse', '--verify', '-q', `${ref}^{commit}`])).ok

/** The branches "merged" is measured against: origin's default branch and its local twin, else main or master, else what the main checkout has open. */
export async function defaultBases(main: string): Promise<string[]> {
  const head = await git(main, ['symbolic-ref', '-q', '--short', 'refs/remotes/origin/HEAD'])
  const named = head.ok && head.stdout !== '' ? [head.stdout, head.stdout.replace(/^origin\//, '')] : []
  const found: string[] = []
  for (const name of new Set([...named, 'main', 'master'])) {
    if (await refExists(main, name)) found.push(name)
  }
  if (found.length > 0) return found
  const current = await git(main, ['rev-parse', '--abbrev-ref', 'HEAD'])
  if (current.ok && current.stdout !== '' && current.stdout !== 'HEAD') return [current.stdout]
  const sha = await git(main, ['rev-parse', 'HEAD'])
  return sha.ok ? [sha.stdout] : []
}

/** Fetches and prunes deleted remote branches. Only called when the user asks. Returns an error text, or null. */
export async function refreshRemotes(main: string): Promise<string | null> {
  const run = await git(main, ['fetch', '--prune', '--quiet'], FETCH_MS)
  return run.ok ? null : run.message || 'git could not fetch.'
}

async function contained(cwd: string, ref: string, bases: readonly string[]): Promise<boolean> {
  for (const base of bases) {
    if ((await git(cwd, ['merge-base', '--is-ancestor', ref, base])).ok) return true
  }
  return false
}

/** A squash or rebase merge leaves no ancestor, but every commit has an equal patch in the base: `git cherry` then lists no `+` line. */
async function patchesInBase(cwd: string, ref: string, bases: readonly string[]): Promise<boolean> {
  for (const base of bases) {
    const run = await git(cwd, ['cherry', base, ref])
    if (run.ok && run.stdout !== '' && !run.stdout.split('\n').some((line) => line.startsWith('+'))) return true
  }
  return false
}

async function mergedOnGithub(cwd: string, sha: string | undefined): Promise<boolean> {
  if (!sha || !/^[0-9a-f]{40}$/i.test(sha)) return false
  return (await git(cwd, ['merge-base', '--is-ancestor', 'HEAD', sha])).ok
}

interface Upstream {
  hasUpstream: boolean
}

async function upstreamOf(main: string, branch: string): Promise<Upstream> {
  const run = await git(main, ['for-each-ref', '--format=%(upstream:short)|%(upstream:track)', `refs/heads/${branch}`])
  const [name = '', track = ''] = run.stdout.split('|')
  return { hasUpstream: run.ok && name !== '' && track !== '[gone]' }
}

const countLines = (text: string): number => text.split('\n').filter((line) => line.trim() !== '').length

async function createdAt(path: string): Promise<number> {
  try {
    const info = await stat(path)
    return info.birthtimeMs > 0 ? info.birthtimeMs : info.mtimeMs
  } catch {
    return Date.now()
  }
}

export interface InspectContext {
  main: string
  bases: readonly string[]
  openPaths: readonly string[]
  mergedHeads: Readonly<Record<string, string>>
}

interface GitFacts {
  merged: boolean
  dirtyFiles: number
  ignoredFiles: number
  ignoredNames: string[]
  ahead: number
  statusKnown: boolean
}

async function readFacts(context: InspectContext, tree: ListedWorktree): Promise<GitFacts> {
  const branch = tree.branch ?? ''
  const status = await git(tree.path, ['status', '--porcelain', '--untracked-files=all'])
  const aheadRun = await git(tree.path, ['rev-list', '--count', 'HEAD', '--not', '--remotes', ...context.bases])
  const ignored = await ignoredData(tree.path, context.main)
  const known = status.ok && aheadRun.ok && ignored !== null
  const counted = known ? Number.parseInt(aheadRun.stdout, 10) : 0
  const onGithub = await mergedOnGithub(tree.path, context.mergedHeads[branch])
  const merged = onGithub || (await contained(tree.path, 'HEAD', context.bases)) || (await patchesInBase(tree.path, 'HEAD', context.bases))
  return {
    merged,
    dirtyFiles: status.ok ? countLines(status.stdout) : 0,
    ignoredFiles: ignored?.length ?? 0,
    ignoredNames: ignored?.slice(0, 3) ?? [],
    // A merged branch's commits are all in the base, by sha or by an equal patch (squash, rebase): none is unpushed work.
    ahead: merged || !Number.isFinite(counted) ? 0 : counted,
    statusKnown: known && Number.isFinite(counted)
  }
}

/** Everything the dialog and the removal check need to know about one linked worktree. */
export async function inspectWorktree(context: InspectContext, tree: ListedWorktree): Promise<CleanupCandidate> {
  const branch = tree.branch ?? ''
  const missing = !existsSync(tree.path)
  const inUse = context.openPaths.some((open) => sameFolder(open, tree.path))
  const upstream = branch === '' ? { hasUpstream: false } : await upstreamOf(context.main, branch)
  const base = { path: tree.path, branch, locked: tree.locked, missing, inUse, hasUpstream: upstream.hasUpstream }
  if (missing) return { ...base, merged: false, sizeBytes: 0, sizeCapped: false, createdAt: Date.now(), dirtyFiles: 0, ignoredFiles: 0, ignoredNames: [], statusKnown: true, ahead: 0 }
  const [facts, size, born] = await Promise.all([readFacts(context, tree), folderSize(tree.path), createdAt(tree.path)])
  return { ...base, ...facts, sizeBytes: size.bytes, sizeCapped: size.capped, createdAt: born }
}

/** Runs the work in small batches so a project with many worktrees does not start hundreds of git processes at once. */
export async function mapLimited<T, R>(items: readonly T[], limit: number, run: (item: T) => Promise<R>): Promise<R[]> {
  const results: R[] = []
  for (let start = 0; start < items.length; start += limit) {
    results.push(...(await Promise.all(items.slice(start, start + limit).map(run))))
  }
  return results
}
