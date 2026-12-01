import { existsSync } from 'node:fs'
import {
  leftoverWorktrees,
  linkedWorktrees,
  parseWorktreeList,
  type CleanupFailure,
  type CleanupItem,
  type CleanupListOptions,
  type CleanupListResult,
  type CleanupResult,
  type ListedWorktree
} from '../shared/worktreeCleanup'
import { isRisky } from '../shared/worktreeHealth'
import { removeWorktreeFolder } from './compare'
import { REPO_BUSY, git, tryLockRepo, unlockRepo } from './gitCommit'
import { defaultBases, inspectWorktree, mapLimited, refreshRemotes, sameFolder, type InspectContext } from './worktreeInspect'

const MAX_ITEMS = 200
const MAX_OPEN = 1000
const INSPECT_AT_ONCE = 4

const text = (value: unknown): value is string => typeof value === 'string' && value !== '' && !value.includes('\0')

async function readTrees(folder: string): Promise<{ ok: true; trees: ListedWorktree[] } | { ok: false; error: string }> {
  const listed = await git(folder, ['worktree', 'list', '--porcelain', '-z'])
  if (!listed.ok) return { ok: false, error: 'This project is not a git repository.' }
  return { ok: true, trees: parseWorktreeList(listed.stdout) }
}

const openList = (value: unknown): string[] => (Array.isArray(value) ? value.filter(text).slice(0, MAX_OPEN) : [])

const SHA = /^[0-9a-f]{40}$/i

function mergedHeadsOf(value: unknown): Record<string, string> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {}
  const heads: Record<string, string> = {}
  for (const [branch, sha] of Object.entries(value as Record<string, unknown>).slice(0, MAX_OPEN)) {
    if (typeof sha === 'string' && SHA.test(sha)) heads[branch] = sha
  }
  return heads
}

function optionsOf(value: unknown): CleanupListOptions {
  const { refresh, mergedHeads } = (value ?? {}) as Record<string, unknown>
  return { refresh: refresh === true, mergedHeads: mergedHeadsOf(mergedHeads) }
}

async function contextFor(main: string, openPaths: string[], mergedHeads: Record<string, string>): Promise<InspectContext> {
  return { main, bases: await defaultBases(main), openPaths, mergedHeads }
}

/** Every linked worktree of the project with what git says about it. `refresh` fetches first, because the user asked for it. */
export async function listCleanup(folder: unknown, openPaths: unknown, rawOptions?: unknown): Promise<CleanupListResult> {
  if (!text(folder)) return { ok: false, error: 'Choose a project first.' }
  const read = await readTrees(folder)
  if (!read.ok) return read
  const main = read.trees[0]?.path
  if (!main) return { ok: true, candidates: [], fetchError: null }
  const options = optionsOf(rawOptions)
  const fetchError = options.refresh ? await refreshRemotes(main) : null
  const context = await contextFor(main, openList(openPaths), options.mergedHeads)
  const candidates = await mapLimited(linkedWorktrees(read.trees), INSPECT_AT_ONCE, (tree) => inspectWorktree(context, tree))
  return { ok: true, candidates, fetchError }
}

/** How many leftover worktrees from closed sessions a project has; cheap, for the notice. */
export async function countCleanup(folder: unknown, openPaths: unknown): Promise<number> {
  if (!text(folder)) return 0
  const read = await readTrees(folder)
  return read.ok ? leftoverWorktrees(read.trees, openList(openPaths)).filter((tree) => existsSync(tree.path)).length : 0
}

function validItems(value: unknown): CleanupItem[] {
  if (!Array.isArray(value)) return []
  return value
    .slice(0, MAX_ITEMS)
    .filter((item): item is CleanupItem => !!item && text(item.path) && typeof item.branch === 'string')
    .map((item) => ({ path: item.path, branch: item.branch, force: item.force === true, deleteBranch: item.deleteBranch === true }))
}

async function deleteBranch(context: InspectContext, branch: string, path: string): Promise<CleanupFailure | null> {
  const soft = await git(context.main, ['branch', '-d', branch])
  if (soft.ok) return null
  const forced = await git(context.main, ['branch', '-D', branch])
  return forced.ok ? null : { path, error: `The folder is gone, but git kept ${branch}: ${soft.message}` }
}

async function removeOne(context: InspectContext, tree: ListedWorktree, item: CleanupItem, merged: boolean): Promise<{ failure?: CleanupFailure; branchDeleted?: string }> {
  if (tree.locked) await git(context.main, ['worktree', 'unlock', tree.path])
  const gone = !existsSync(tree.path)
  const problem = gone ? null : await removeWorktreeFolder(context.main, tree.path, item.force)
  if (problem) return { failure: { path: item.path, error: problem } }
  await git(context.main, ['worktree', 'prune'])
  if (!item.deleteBranch || !merged || item.branch === '') return {}
  const failure = await deleteBranch(context, item.branch, item.path)
  return failure ? { failure } : { branchDeleted: item.branch }
}

async function removeChecked(context: InspectContext, trees: ListedWorktree[], item: CleanupItem): Promise<{ failure?: CleanupFailure; branchDeleted?: string }> {
  const tree = trees.find((candidate) => sameFolder(candidate.path, item.path))
  if (!tree || (tree.branch ?? '') !== item.branch) return { failure: { path: item.path, error: 'That worktree is gone or was changed since the list was made.' } }
  const health = await inspectWorktree(context, tree)
  if (health.inUse) return { failure: { path: item.path, error: 'A session is using that worktree, so it was kept.' } }
  if (isRisky(health) && !item.force) return { failure: { path: item.path, error: 'It gained uncommitted or unpushed work since the list was made, so it was kept.' } }
  return removeOne(context, tree, item, health.merged)
}

async function runLocked(context: InspectContext, trees: ListedWorktree[], items: CleanupItem[]): Promise<CleanupResult> {
  const linked = linkedWorktrees(trees)
  const removed: string[] = []
  const branchesDeleted: string[] = []
  const failed: CleanupFailure[] = []
  for (const item of items) {
    const done = await removeChecked(context, linked, item)
    if (done.branchDeleted) branchesDeleted.push(done.branchDeleted)
    if (done.failure) failed.push(done.failure)
    else removed.push(item.path)
  }
  return { ok: true, removed, branchesDeleted, failed }
}

/**
 * Removes the chosen worktrees. Each item is matched against git's own list and inspected again right before removal:
 * a worktree a session uses is never removed, and one that turned risky is kept unless the item says to force it.
 * The folder removal unlinks every junction first, so a node_modules link into another checkout is never followed.
 */
export async function runCleanup(request: unknown): Promise<CleanupResult> {
  const { repo, openPaths, items, mergedHeads } = (request ?? {}) as Record<string, unknown>
  const chosen = validItems(items)
  if (!text(repo) || chosen.length === 0) return { ok: false, error: 'Choose at least one worktree to remove.' }
  const read = await readTrees(repo)
  if (!read.ok) return read
  const main = read.trees[0]?.path
  if (!main) return { ok: false, error: 'This project is not a git repository.' }
  if (!tryLockRepo(main)) return { ok: false, error: REPO_BUSY }
  try {
    return await runLocked(await contextFor(main, openList(openPaths), mergedHeadsOf(mergedHeads)), read.trees, chosen)
  } finally {
    unlockRepo(main)
  }
}
