import { existsSync, realpathSync } from 'node:fs'
import { lstat, readdir, readFile, rmdir } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import type { PrTidyRequest, PrTidyResult } from '../shared/prWatch'
import { parseWorktreeList, samePath } from '../shared/worktreeCleanup'
import { matchesWorktreeInclude, parseWorktreeInclude, WORKTREE_SKIP_DIRS } from '../shared/worktreeSetup'
import { detachLinks, scanLinks, unlinkAll } from './folderLinks'
import { git } from './gitCommit'

export { scanLinks, unlinkAll }

/** The real path, so /var/... matches the /private/var/... that git lists on macOS. */
function canonical(path: string): string {
  try { return realpathSync.native(path) } catch { return path }
}

const SLOW_MS = 60_000
const RETRIES = 6
const RETRY_MS = 500

const count = (text: string): number => text.split('\n').filter((line) => line.trim() !== '').length

async function unpushedCommits(path: string, headSha: string, strict: boolean): Promise<number> {
  if (/^[0-9a-f]{40}$/i.test(headSha)) {
    const onPr = await git(path, ['merge-base', '--is-ancestor', 'HEAD', headSha])
    if (onPr.ok) return 0
  }
  if (strict) return 1
  const ahead = await git(path, ['rev-list', '--count', 'HEAD', '--not', '--remotes'])
  const n = ahead.ok ? Number.parseInt(ahead.stdout, 10) : 1
  return Number.isFinite(n) ? n : 1
}

const SKIPPED = new Set<string>(WORKTREE_SKIP_DIRS)

/** Ignored files worth keeping: everything but build and dependency folders and the copies .worktreeinclude made from the main checkout. */
export function ignoredBlockers(paths: readonly string[], includeRules: readonly string[]): string[] {
  return paths.filter((path) => {
    const parts = path.replace(/\/+$/, '').split('/')
    if (parts.some((part) => SKIPPED.has(part.toLowerCase()))) return false
    return !matchesWorktreeInclude(path, includeRules)
  })
}

async function includeRulesOf(repo: string): Promise<string[]> {
  const text = await readFile(join(repo, '.worktreeinclude'), 'utf8').catch(() => '')
  return parseWorktreeInclude(text)
}

/** The ignored files in the worktree that are not disposable, or null when git could not say. */
export async function ignoredData(tree: string, repo: string): Promise<string[] | null> {
  const listed = await git(tree, ['status', '--porcelain', '--ignored'])
  if (!listed.ok) return null
  const entries = listed.stdout.split('\n').filter((line) => line.startsWith('!! ')).map((line) => line.slice(3).trim())
  const files: string[] = []
  for (const entry of entries) {
    if (!entry.endsWith('/')) {
      files.push(entry)
      continue
    }
    if (entry.replace(/\/+$/, '').split('/').some((part) => SKIPPED.has(part.toLowerCase()))) continue
    const inside = await git(tree, ['ls-files', '--others', '--ignored', '--exclude-standard', '--', entry])
    files.push(...(inside.ok ? inside.stdout.split('\n').filter((line) => line.trim() !== '') : [entry]))
  }
  return ignoredBlockers(files, await includeRulesOf(repo))
}

const pause = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms))

/** The folder git leaves behind when a process still held it as its working directory. Only an empty folder goes, with no recursion. */
async function removeEmptyFolder(path: string): Promise<boolean> {
  for (let attempt = 1; attempt <= RETRIES; attempt += 1) {
    try {
      if ((await readdir(path)).length > 0) return false
      await rmdir(path)
      return true
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return true
      await pause(RETRY_MS * attempt)
    }
  }
  return !existsSync(path)
}

/** Windows can hold a folder for a moment after the terminal inside it stops. */
async function removeWithRetry(repo: string, path: string): Promise<{ ok: boolean; message: string }> {
  let result = await git(repo, ['worktree', 'remove', path], SLOW_MS)
  for (let attempt = 1; !result.ok && existsSync(path) && attempt < RETRIES; attempt += 1) {
    if (/is not a working tree/i.test(result.message)) return { ok: await removeEmptyFolder(path), message: result.message }
    await pause(RETRY_MS * attempt)
    result = await git(repo, ['worktree', 'remove', path], SLOW_MS)
  }
  return result
}

const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`

/**
 * Removes a session's worktree after a merge. It refuses when the folder has uncommitted changes or commits that
 * are on no remote, and it unlinks every symlink and junction first so no file outside the worktree can be deleted.
 */
export async function removeWorktreeSafely(request: PrTidyRequest): Promise<PrTidyResult> {
  const { repo, path, branch, headSha, strict, dryRun } = request
  if (typeof repo !== 'string' || typeof path !== 'string' || typeof branch !== 'string' || !repo || !path) return { ok: false, error: 'There is no worktree to remove.' }
  const listed = await git(repo, ['worktree', 'list', '--porcelain', '-z'])
  if (!listed.ok) return { ok: false, error: 'This project is not a git repository.' }
  const trees = parseWorktreeList(listed.stdout)
  const wanted = canonical(path)
  const matches = (listedPath: string): boolean => samePath(listedPath, path) || samePath(canonical(listedPath), wanted)
  const tree = trees.find((item) => matches(item.path))
  if (!tree || matches(trees[0]?.path ?? '')) return { ok: false, error: 'That folder is not a linked worktree of this project, so it was left alone.' }
  if (!existsSync(tree.path)) {
    await git(repo, ['worktree', 'prune'])
    return { ok: true }
  }
  const info = await lstat(tree.path).catch(() => null)
  if (!info || info.isSymbolicLink() || !info.isDirectory()) return { ok: false, error: `${resolve(tree.path)} is not a plain folder, so it was left alone.` }
  const status = await git(tree.path, ['status', '--porcelain'])
  if (!status.ok) return { ok: false, error: 'Could not check the worktree for changes, so it was kept.' }
  if (count(status.stdout) > 0) return { ok: false, error: `The worktree has ${plural(count(status.stdout), 'uncommitted change')}, so it was kept.` }
  const ignored = await ignoredData(tree.path, trees[0]?.path ?? repo)
  if (ignored === null) return { ok: false, error: 'Could not check the worktree for ignored files, so it was kept.' }
  if (ignored.length > 0) {
    const names = ignored.slice(0, 3).join(', ')
    return { ok: false, error: `The worktree has ${plural(ignored.length, 'ignored file')} that git does not track (${names}${ignored.length > 3 ? ', ...' : ''}), so it was kept.` }
  }
  const unpushed = await unpushedCommits(tree.path, headSha, strict === true)
  if (unpushed > 0) return { ok: false, error: `The worktree has ${plural(unpushed, 'commit')} that are not on any remote, so it was kept.` }
  if (dryRun) return { ok: true }
  const unsafe = await detachLinks(tree.path)
  if (unsafe) return { ok: false, error: unsafe }
  const removed = await removeWithRetry(repo, tree.path)
  await git(repo, ['worktree', 'prune'])
  if (!removed.ok && existsSync(tree.path)) return { ok: false, error: `git could not remove the worktree: ${removed.message.split('\n')[0]}` }
  return { ok: true }
}
