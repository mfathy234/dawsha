import { isOwnBranch, isOwnWorktree } from './mergeBack'
import { normalizePath } from './sessionMatch'
import { isRemovable, isRisky, riskReasons } from './worktreeHealth'

/** One entry of `git worktree list`. */
export interface ListedWorktree {
  path: string
  branch: string | null
  locked: boolean
}

/** A linked worktree of a project, with what the cleanup dialog shows about it. */
export interface CleanupCandidate {
  path: string
  /** Empty for a detached head. */
  branch: string
  /** The branch is contained in the project's default branch, or its pull request was merged. */
  merged: boolean
  sizeBytes: number
  /** The folder was too big to count in full, so the size is a lower bound. */
  sizeCapped: boolean
  createdAt: number
  /** Uncommitted and untracked files. */
  dirtyFiles: number
  /** Git-ignored files that are not build or dependency folders, such as .env; removing the folder deletes them. */
  ignoredFiles: number
  /** The first few of those, by path. */
  ignoredNames: string[]
  /** git could answer every question about the folder. */
  statusKnown: boolean
  locked: boolean
  /** The folder is gone and git only remembers it. */
  missing: boolean
  /** Commits on no remote branch and not in the default branch. */
  ahead: number
  hasUpstream: boolean
  /** A running Dawsha session uses the folder. */
  inUse: boolean
}

export interface CleanupListOptions {
  /** Fetch with --prune first; only when the user pressed Refresh. */
  refresh: boolean
  /** Branch to head commit of pull requests known to be merged. */
  mergedHeads: Record<string, string>
}

export interface CleanupItem {
  path: string
  branch: string
  /** Remove even though the worktree is risky: uncommitted files or unpushed commits are then lost. */
  force: boolean
  /** Also delete the branch, which is only done when it is merged. */
  deleteBranch: boolean
}

export interface CleanupRequest {
  repo: string
  /** Worktrees that still have an open session; they are never removed. */
  openPaths: string[]
  items: CleanupItem[]
  /** Branch to head commit of pull requests known to be merged. */
  mergedHeads?: Record<string, string>
}

export type CleanupListResult = { ok: true; candidates: CleanupCandidate[]; fetchError: string | null } | { ok: false; error: string }

export interface CleanupFailure {
  path: string
  error: string
}

export type CleanupResult =
  | { ok: true; removed: string[]; branchesDeleted: string[]; failed: CleanupFailure[] }
  | { ok: false; error: string }

/** More leftover worktrees than this make the app offer a cleanup. */
export const NUDGE_OVER = 3

/** Reads `git worktree list --porcelain -z`: NUL-separated fields, one entry per `worktree` field. */
export function parseWorktreeList(stdout: string): ListedWorktree[] {
  const found: ListedWorktree[] = []
  for (const field of stdout.split('\0')) {
    if (field.startsWith('worktree ')) found.push({ path: field.slice('worktree '.length), branch: null, locked: false })
    else if ((field === 'locked' || field.startsWith('locked ')) && found.length > 0) found[found.length - 1] = { ...found[found.length - 1], locked: true }
    else if (field.startsWith('branch ') && found.length > 0) {
      const last = found[found.length - 1]
      found[found.length - 1] = { ...last, branch: field.slice('branch '.length).replace(/^refs\/heads\//, '') }
    }
  }
  return found
}

export const samePath = (a: string, b: string): boolean => normalizePath(a) === normalizePath(b)

/** The linked worktrees Dawsha made for sessions (never the main checkout, never one the user made) that no open session uses. */
export function leftoverWorktrees(listed: readonly ListedWorktree[], openPaths: readonly string[]): ListedWorktree[] {
  return listed
    .slice(1)
    .filter((tree) => tree.branch !== null && isOwnWorktree(tree.path) && isOwnBranch(tree.branch) && !openPaths.some((open) => samePath(open, tree.path)))
}

/** Every linked worktree of the project: never the main checkout. */
export const linkedWorktrees = (listed: readonly ListedWorktree[]): ListedWorktree[] => listed.slice(1)

export interface CleanupPlan {
  items: CleanupItem[]
  /** Ticked worktrees that may lose work, for the extra confirm. */
  risky: CleanupCandidate[]
  /** Folders that will be deleted. */
  folders: string[]
  /** Branches that would be deleted if the box is ticked: ticked rows whose branch is merged. */
  mergedBranches: string[]
}

export function cleanupPlan(candidates: readonly CleanupCandidate[], ticks: ReadonlySet<string>, deleteBranches: boolean): CleanupPlan {
  const chosen = candidates.filter((candidate) => ticks.has(candidate.path) && isRemovable(candidate))
  return {
    items: chosen.map((candidate) => ({
      path: candidate.path,
      branch: candidate.branch,
      force: isRisky(candidate),
      deleteBranch: deleteBranches && candidate.merged && candidate.branch !== ''
    })),
    risky: chosen.filter(isRisky),
    folders: chosen.map((candidate) => candidate.path),
    mergedBranches: chosen.filter((candidate) => candidate.merged && candidate.branch !== '').map((candidate) => candidate.branch)
  }
}

const plural = (count: number, one: string, many: string): string => `${count} ${count === 1 ? one : many}`

export const removeLabel = (count: number): string => `Remove ${plural(count, 'worktree', 'worktrees')}`

export const cleanupTitle = (project: string): string => `Clean up worktrees in ${project}`

export const branchLabel = (candidate: Pick<CleanupCandidate, 'branch'>): string => (candidate.branch === '' ? '(detached head)' : candidate.branch)

export const CLEANUP_INTRO = 'Worktrees that are merged and clean are ticked. Risky ones are never ticked and ask once more. A worktree a session is using cannot be removed.'

export const SAFE_REMOVAL_NOTE =
  'Their branches are merged and they have no uncommitted or unpushed work. The folders are deleted, including ignored files such as .env, and git forgets the worktrees. Pushed or merged commits are not affected.'

export const RISKY_REMOVAL_NOTE =
  'Some of these may hold work that exists nowhere else. The folders are deleted, including ignored files such as .env, and git forgets the worktrees.'

export const confirmRemovalTitle = (count: number): string => `${removeLabel(count)}?`

export const confirmRemovalBody = (plan: CleanupPlan): string => (plan.risky.length > 0 ? RISKY_REMOVAL_NOTE : SAFE_REMOVAL_NOTE)

export const CONFIRM_RISKS_TITLE = 'Remove worktrees that may lose work?'

export const confirmRisksBody = (risky: readonly CleanupCandidate[]): string =>
  `This work will be lost for good: ${risky.map((candidate) => `${branchLabel(candidate)} (${riskReasons(candidate).join(', ')})`).join('; ')}.`

export const confirmRisksLabel = (risky: readonly CleanupCandidate[]): string =>
  risky.length === 1 ? `Remove ${branchLabel(risky[0])} and lose its work` : `Remove ${risky.length} worktrees and lose their work`

export const RESULTS_TITLE = 'Worktree cleanup results'

export interface ResultRow {
  path: string
  /** Null when the folder was removed. */
  error: string | null
}

/** One row per folder the user asked to remove, in the order asked. */
export function resultRows(result: Extract<CleanupResult, { ok: true }>, folders: readonly string[]): ResultRow[] {
  return folders.map((path) => {
    const failure = result.failed.find((entry) => samePath(entry.path, path))
    return { path, error: failure ? failure.error : null }
  })
}

export function resultSummary(result: Extract<CleanupResult, { ok: true }>): string {
  const base = `Removed ${plural(result.removed.length, 'worktree', 'worktrees')}`
  const branches = result.branchesDeleted.length > 0 ? ` and ${plural(result.branchesDeleted.length, 'branch', 'branches')}` : ''
  const failed = result.failed.length > 0 ? ` ${plural(result.failed.length, 'worktree was', 'worktrees were')} kept: ${result.failed[0].error}` : ''
  return `${base}${branches}.${failed}`
}

export const emptyText = (project: string): string => `${project} has no linked worktrees.`

export const branchOptionLabel = (merged: readonly string[]): string =>
  merged.length > 0 ? `Also delete the merged branches (${merged.join(', ')})` : 'Also delete the merged branches'

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB']

export function formatSize(bytes: number, capped = false): string {
  let value = Math.max(0, bytes)
  let unit = 0
  while (value >= 1000 && unit < UNITS.length - 1) {
    value /= 1024
    unit += 1
  }
  const text = unit === 0 || value >= 100 ? String(Math.round(value)) : value.toFixed(1)
  return `${text} ${UNITS[unit]}${capped ? '+' : ''}`
}

const DAY_MS = 86_400_000

export function formatAge(createdAt: number, now: number): string {
  const days = Math.floor(Math.max(0, now - createdAt) / DAY_MS)
  if (days < 1) return 'today'
  if (days < 60) return plural(days, 'day', 'days')
  return plural(Math.floor(days / 30), 'month', 'months')
}

/** "214 MB · 3 days" */
export const candidateDetail = (candidate: CleanupCandidate, now: number): string =>
  candidate.missing ? 'folder missing' : [formatSize(candidate.sizeBytes, candidate.sizeCapped), formatAge(candidate.createdAt, now)].join(' · ')

/** Whether to show the "clean up" toast: only above the limit, and again only when more have piled up since the last offer. */
export const shouldOfferCleanup = (count: number, alreadyOffered: number): boolean => count > NUDGE_OVER && count > alreadyOffered

export const nudgeText = (project: string, count: number): string => `${project} has ${count} worktrees left from closed sessions.`
