import type { CleanupCandidate } from './worktreeCleanup'

/** What git knows about a worktree that decides whether removing it could lose work. */
export type WorktreeHealth = Pick<
  CleanupCandidate,
  'statusKnown' | 'locked' | 'missing' | 'dirtyFiles' | 'ignoredFiles' | 'ahead' | 'hasUpstream' | 'merged' | 'inUse'
>

/** Uncommitted changes, commits that exist nowhere else, a lock, or a state git could not confirm. A folder that is gone has nothing to lose. */
export const isRisky = (health: WorktreeHealth): boolean =>
  !health.missing && (!health.statusKnown || health.locked || health.dirtyFiles > 0 || health.ignoredFiles > 0 || health.ahead > 0 || (!health.hasUpstream && !health.merged))

/** The folder is gone, or git confirmed the branch is merged and the tree is clean with nothing unpushed. */
export const isSafe = (health: WorktreeHealth): boolean =>
  health.missing || (health.statusKnown && health.merged && health.dirtyFiles === 0 && health.ignoredFiles === 0 && health.ahead === 0 && !health.locked)

/** A worktree a running session uses is never offered for removal. */
export const isRemovable = (health: Pick<WorktreeHealth, 'inUse'>): boolean => !health.inUse

export type WorktreeFilter = 'all' | 'safe' | 'risky'

export const FILTERS: readonly { id: WorktreeFilter; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'safe', label: 'Merged & clean' },
  { id: 'risky', label: 'Risky' }
]

export function matchesFilter(health: WorktreeHealth, filter: WorktreeFilter): boolean {
  if (filter === 'safe') return isSafe(health) && isRemovable(health)
  if (filter === 'risky') return isRisky(health)
  return true
}

export const visibleCandidates = (candidates: readonly CleanupCandidate[], filter: WorktreeFilter): CleanupCandidate[] =>
  candidates.filter((candidate) => matchesFilter(candidate, filter))

export const filterCount = (candidates: readonly CleanupCandidate[], filter: WorktreeFilter): number => visibleCandidates(candidates, filter).length

export type BadgeTone = 'good' | 'warn' | 'info'

export interface Badge {
  label: string
  tone: BadgeTone
}

const plural = (count: number, one: string, many: string): string => `${count} ${count === 1 ? one : many}`

/** ".env and 2 more": the first ignored file, and how many others there are. */
export function ignoredSummary(candidate: Pick<CleanupCandidate, 'ignoredFiles' | 'ignoredNames'>): string {
  const first = candidate.ignoredNames[0] ?? 'ignored files'
  const more = candidate.ignoredFiles - 1
  return more > 0 ? `${first} and ${more} more` : first
}

/** The chips on a row, most important first. */
export function badgesOf(candidate: CleanupCandidate): Badge[] {
  const badges: Badge[] = []
  if (candidate.inUse) badges.push({ label: 'In use', tone: 'info' })
  if (candidate.missing) badges.push({ label: 'Folder missing', tone: 'good' })
  if (candidate.merged) badges.push({ label: 'Merged', tone: 'good' })
  if (candidate.missing) return badges
  if (!candidate.statusKnown) badges.push({ label: 'Status unknown', tone: 'warn' })
  if (candidate.locked) badges.push({ label: 'Locked', tone: 'warn' })
  if (candidate.dirtyFiles > 0) badges.push({ label: plural(candidate.dirtyFiles, 'uncommitted file', 'uncommitted files'), tone: 'warn' })
  if (candidate.ignoredFiles > 0) badges.push({ label: `${plural(candidate.ignoredFiles, 'ignored file', 'ignored files')} (${ignoredSummary(candidate)})`, tone: 'warn' })
  if (candidate.ahead > 0) badges.push({ label: plural(candidate.ahead, 'unpushed commit', 'unpushed commits'), tone: 'warn' })
  if (!candidate.hasUpstream && !candidate.merged) badges.push({ label: 'Never pushed', tone: 'warn' })
  return badges
}

/** Rows start ticked when they are safe to remove and no session uses them. */
export const initialTicks = (candidates: readonly CleanupCandidate[]): ReadonlySet<string> =>
  new Set(candidates.filter((candidate) => isSafe(candidate) && isRemovable(candidate)).map((candidate) => candidate.path))

export function toggled(ticks: ReadonlySet<string>, path: string, on: boolean): ReadonlySet<string> {
  const next = new Set(ticks)
  if (on) next.add(path)
  else next.delete(path)
  return next
}

/** Ticks for every row of a filter at once; rows a session uses are never ticked. */
export function tickedAll(ticks: ReadonlySet<string>, rows: readonly CleanupCandidate[], on: boolean): ReadonlySet<string> {
  const next = new Set(ticks)
  for (const row of rows) {
    if (!isRemovable(row)) continue
    if (on) next.add(row.path)
    else next.delete(row.path)
  }
  return next
}

/** Why removing a risky worktree would lose something, as short phrases. */
export function riskReasons(candidate: CleanupCandidate): string[] {
  if (!isRisky(candidate)) return []
  const reasons: string[] = []
  if (!candidate.statusKnown) reasons.push('its state could not be read')
  if (candidate.locked) reasons.push('it is locked')
  if (candidate.dirtyFiles > 0) reasons.push(plural(candidate.dirtyFiles, 'uncommitted file', 'uncommitted files'))
  if (candidate.ignoredFiles > 0) reasons.push(`${plural(candidate.ignoredFiles, 'ignored file', 'ignored files')} git does not track (${ignoredSummary(candidate)})`)
  if (candidate.ahead > 0) reasons.push(plural(candidate.ahead, 'unpushed commit', 'unpushed commits'))
  if (!candidate.hasUpstream && !candidate.merged) reasons.push('its branch was never pushed or merged')
  return reasons
}
