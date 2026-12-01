import { describe, expect, it } from 'vitest'
import type { CleanupCandidate } from '../../src/shared/worktreeCleanup'
import {
  badgesOf,
  filterCount,
  initialTicks,
  isRemovable,
  isRisky,
  isSafe,
  matchesFilter,
  riskReasons,
  tickedAll,
  toggled,
  visibleCandidates
} from '../../src/shared/worktreeHealth'

const row = (over: Partial<CleanupCandidate> = {}): CleanupCandidate => ({
  path: 'C:/work/api-a',
  branch: 'feature/a',
  merged: true,
  sizeBytes: 1,
  sizeCapped: false,
  createdAt: 0,
  dirtyFiles: 0,
  ignoredFiles: 0,
  ignoredNames: [],
  statusKnown: true,
  locked: false,
  missing: false,
  ahead: 0,
  hasUpstream: true,
  inUse: false,
  ...over
})

describe('isSafe', () => {
  it('needs a known, merged, clean, unpushed-free and unlocked worktree', () => {
    expect(isSafe(row())).toBe(true)
    expect(isSafe(row({ statusKnown: false }))).toBe(false)
    expect(isSafe(row({ merged: false }))).toBe(false)
    expect(isSafe(row({ dirtyFiles: 1 }))).toBe(false)
    expect(isSafe(row({ ahead: 2 }))).toBe(false)
    expect(isSafe(row({ locked: true }))).toBe(false)
  })

  it('counts a folder that is gone as safe whatever else is true', () => {
    expect(isSafe(row({ missing: true, merged: false, dirtyFiles: 3, locked: true, statusKnown: false }))).toBe(true)
  })
})

describe('isRisky', () => {
  it('is risky for every kind of work that could be lost', () => {
    expect(isRisky(row({ statusKnown: false }))).toBe(true)
    expect(isRisky(row({ locked: true }))).toBe(true)
    expect(isRisky(row({ dirtyFiles: 1 }))).toBe(true)
    expect(isRisky(row({ ahead: 1 }))).toBe(true)
    expect(isRisky(row({ hasUpstream: false, merged: false }))).toBe(true)
  })

  it('is not risky when merged without an upstream, or on a remote branch that is not merged yet', () => {
    expect(isRisky(row({ hasUpstream: false, merged: true }))).toBe(false)
    expect(isRisky(row({ hasUpstream: true, merged: false }))).toBe(false)
  })

  it('is never risky for a missing folder', () => {
    expect(isRisky(row({ missing: true, dirtyFiles: 5, statusKnown: false }))).toBe(false)
  })

  it('can be neither safe nor risky: pushed, clean, not merged', () => {
    const pushed = row({ merged: false })
    expect(isSafe(pushed)).toBe(false)
    expect(isRisky(pushed)).toBe(false)
  })
})

describe('filters', () => {
  const safe = row({ path: 's' })
  const risky = row({ path: 'r', dirtyFiles: 1 })
  const busy = row({ path: 'b', inUse: true })
  const rows = [safe, risky, busy]

  it('lists everything under All', () => {
    expect(visibleCandidates(rows, 'all')).toHaveLength(3)
  })

  it('keeps Merged & clean to rows that can be removed', () => {
    expect(visibleCandidates(rows, 'safe').map((r) => r.path)).toEqual(['s'])
    expect(matchesFilter(busy, 'safe')).toBe(false)
  })

  it('counts the risky ones, including one in use', () => {
    expect(filterCount(rows, 'risky')).toBe(1)
    expect(filterCount([row({ inUse: true, dirtyFiles: 1 })], 'risky')).toBe(1)
  })
})

describe('ticks', () => {
  const safe = row({ path: 's' })
  const risky = row({ path: 'r', dirtyFiles: 1 })
  const busy = row({ path: 'b', inUse: true })
  const gone = row({ path: 'g', missing: true, merged: false })

  it('pre-ticks only safe rows nobody uses, and a missing folder', () => {
    expect([...initialTicks([safe, risky, busy, gone])]).toEqual(['s', 'g'])
  })

  it('toggles without changing the old set', () => {
    const ticks = initialTicks([safe, risky])
    const next = toggled(ticks, 'r', true)
    expect(next.has('r')).toBe(true)
    expect(ticks.has('r')).toBe(false)
    expect(toggled(next, 'r', false).has('r')).toBe(false)
  })

  it('ticks and unticks a whole group, skipping rows in use', () => {
    const all = tickedAll(new Set(), [safe, risky, busy], true)
    expect([...all]).toEqual(['s', 'r'])
    expect([...tickedAll(all, [safe], false)]).toEqual(['r'])
  })

  it('never lets a row in use be removable', () => {
    expect(isRemovable(busy)).toBe(false)
  })
})

describe('badges and reasons', () => {
  it('shows Merged for a clean merged worktree', () => {
    expect(badgesOf(row()).map((b) => b.label)).toEqual(['Merged'])
  })

  it('shows what is at stake on a risky one, in a stable order', () => {
    const labels = badgesOf(row({ merged: false, hasUpstream: false, dirtyFiles: 2, ahead: 1, locked: true })).map((b) => b.label)
    expect(labels).toEqual(['Locked', '2 uncommitted files', '1 unpushed commit', 'Never pushed'])
  })

  it('shows In use first and Status unknown when git could not say', () => {
    expect(badgesOf(row({ inUse: true, merged: false, statusKnown: false })).map((b) => b.label)).toEqual(['In use', 'Status unknown'])
  })

  it('shows only the missing folder for a missing worktree', () => {
    expect(badgesOf(row({ missing: true, merged: false, dirtyFiles: 4 })).map((b) => b.label)).toEqual(['Folder missing'])
  })

  it('explains each risk in words, and nothing for a safe row', () => {
    expect(riskReasons(row())).toEqual([])
    expect(riskReasons(row({ statusKnown: false, merged: false, hasUpstream: false }))).toEqual(['its state could not be read', 'its branch was never pushed or merged'])
  })
})

describe('ignored files', () => {
  const withEnv = row({ path: 'e', ignoredFiles: 1, ignoredNames: ['.env'] })

  it('make a merged, clean worktree risky, not safe and not pre-ticked', () => {
    expect(isRisky(withEnv)).toBe(true)
    expect(isSafe(withEnv)).toBe(false)
    expect([...initialTicks([withEnv, row({ path: 'ok' })])]).toEqual(['ok'])
  })

  it('show a badge that names the first file and counts the rest, and say so in the second confirm', () => {
    expect(badgesOf(withEnv).map((badge) => badge.label)).toContain('1 ignored file (.env)')
    const many = row({ ignoredFiles: 3, ignoredNames: ['.env', 'a', 'b'] })
    expect(badgesOf(many).map((badge) => badge.label)).toContain('3 ignored files (.env and 2 more)')
    expect(riskReasons(many)).toEqual(['3 ignored files git does not track (.env and 2 more)'])
  })
})
