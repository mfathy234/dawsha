import { describe, expect, it } from 'vitest'
import { DEFAULT_COMPANION, EMPTY_STATS, sanitizeCompanion } from '../../src/shared/companion'
import {
  askText, buildRecap, bumpStat, dayKey, effectivePalette, FOCUS_MS, focusActive, focusLabel, focusLeft, focusProgress, holdToast, inQuietHours, nudgeDue, nudgeText, pipMenu, rollStats, streakNow, walkSpot,
  type PipEvent
} from '../../src/shared/pip'

const quiet = { quietHours: true, quietFrom: '22:00', quietTo: '07:00' }

describe('quiet hours', () => {
  it('wraps past midnight and is off when disabled', () => {
    expect(inQuietHours(quiet, 23 * 60)).toBe(true)
    expect(inQuietHours(quiet, 3 * 60)).toBe(true)
    expect(inQuietHours(quiet, 7 * 60)).toBe(false)
    expect(inQuietHours(quiet, 12 * 60)).toBe(false)
    expect(inQuietHours({ ...quiet, quietHours: false }, 23 * 60)).toBe(false)
  })

  it('handles a same-day window and ignores an empty or broken one', () => {
    const day = { quietHours: true, quietFrom: '13:00', quietTo: '14:30' }
    expect(inQuietHours(day, 13 * 60 + 29)).toBe(true)
    expect(inQuietHours(day, 14 * 60 + 30)).toBe(false)
    expect(inQuietHours({ ...day, quietTo: '13:00' }, 13 * 60)).toBe(false)
    expect(inQuietHours({ ...day, quietFrom: 'soon' }, 13 * 60)).toBe(false)
  })
})

describe('focus timer', () => {
  it('counts down, labels and fills a bar', () => {
    const until = 1_000_000 + FOCUS_MS
    expect(focusActive(until, 1_000_000)).toBe(true)
    expect(focusActive(until, until)).toBe(false)
    expect(focusLeft(until, until + 5)).toBe(0)
    expect(focusLabel(FOCUS_MS)).toBe('25:00')
    expect(focusLabel(18 * 60_000 + 41_200)).toBe('18:42')
    expect(focusProgress(FOCUS_MS)).toBe(0)
    expect(focusProgress(0)).toBe(1)
    expect(focusProgress(FOCUS_MS / 2)).toBeCloseTo(0.5)
  })

  it('holds quiet notices but lets needs-you and errors through', () => {
    expect(holdToast(true, 'info', 'app')).toBe(true)
    expect(holdToast(true, 'info', undefined)).toBe(true)
    expect(holdToast(true, 'info', 'needs')).toBe(false)
    expect(holdToast(true, 'info', 'http')).toBe(false)
    expect(holdToast(true, 'error', 'app')).toBe(false)
    expect(holdToast(false, 'info', 'app')).toBe(false)
  })
})

describe('counters', () => {
  it('restart each day and keep a streak of days with a cheer', () => {
    let stats = bumpStat(EMPTY_STATS, 'cheers', '2026-12-16')
    stats = bumpStat(stats, 'pets', '2026-12-16')
    expect(stats).toMatchObject({ day: '2026-12-16', cheers: 1, pets: 1, streak: 1 })
    stats = bumpStat(stats, 'cheers', '2026-12-16')
    expect(stats).toMatchObject({ cheers: 2, streak: 1 })
    stats = bumpStat(stats, 'cheers', '2026-12-17')
    expect(stats).toMatchObject({ day: '2026-12-17', cheers: 1, pets: 0, streak: 2 })
    expect(streakNow(stats, '2026-12-17')).toBe(2)
    expect(streakNow(stats, '2026-12-18')).toBe(2)
    expect(streakNow(stats, '2026-12-19')).toBe(0)
    expect(bumpStat(stats, 'cheers', '2026-12-20').streak).toBe(1)
    expect(rollStats(stats, '2026-12-17')).toBe(stats)
    expect(dayKey(new Date(2026, 0, 5))).toBe('2026-01-05')
  })

  it('are sanitised with the settings', () => {
    expect(sanitizeCompanion({ stats: { day: 'today', cheers: -4, pets: 2.7, naps: 'x', streak: 3, lastCheerDay: '2026-12-16' } }).stats).toEqual({ day: '', cheers: 0, pets: 2, naps: 0, streak: 3, lastCheerDay: '2026-12-16' })
    expect(sanitizeCompanion({ quietFrom: '25:00', quietTo: '06:30', focusUntil: -1 })).toMatchObject({ quietFrom: DEFAULT_COMPANION.quietFrom, quietTo: '06:30', focusUntil: 0 })
    expect(sanitizeCompanion({ walks: false, matchAccent: true })).toMatchObject({ walks: false, matchAccent: true, recap: true })
  })
})

describe('recap', () => {
  const at = 1_000
  const events: PipEvent[] = [
    { type: 'finished', at, paneId: 'a', name: 'Relay chat', files: 8 },
    { type: 'merged', at, number: 78, name: 'x' },
    { type: 'waited', at, paneId: 'p', name: 'Platforms', ms: 6 * 60_000 },
    { type: 'waited', at, paneId: 'q', name: 'Quick', ms: 10_000 }
  ]

  it('summarises what finished, merged and waited, and points at the one that waited', () => {
    const recap = buildRecap(events, [], 42 * 60_000, at)
    expect(recap.headline).toBe('Welcome back! 42 min away.')
    expect(recap.lines).toEqual(['Relay chat finished (8 files)', 'PR #78 merged', 'Platforms waited 6 min for you'])
    expect(recap.topPane).toBe('p')
  })

  it('prefers a session that still needs you and groups many finished ones', () => {
    const many: PipEvent[] = ['a', 'b', 'c', 'd'].map((id) => ({ type: 'finished', at, paneId: id, name: id.toUpperCase(), files: null }))
    const recap = buildRecap(many, [{ paneId: 'z', name: 'Zed', since: at - 3 * 60_000 }], 90 * 60_000, at)
    expect(recap.headline).toBe('Welcome back! 1 h 30 min away.')
    expect(recap.lines[0]).toBe('4 sessions finished: A, B, C…')
    expect(recap.lines).toContain('Zed waited 3 min for you and still does')
    expect(recap.topPane).toBe('z')
  })

  it('is empty when nothing happened and reads as a day recap without an away time', () => {
    expect(buildRecap([], [], 20 * 60_000, at).lines).toEqual([])
    expect(buildRecap([], [], null, at).headline).toBe('Your day so far')
  })
})

describe('menu, walking, asking, nudging', () => {
  it('lists the actions in order with the needs count and a state-aware focus and nap', () => {
    const menu = pipMenu({ needs: 2, focusActive: false, napping: false })
    expect(menu.map((item) => item.id)).toEqual(['needs', 'start', 'recap', 'focus', 'pet', 'nap', 'customize', 'hide'])
    expect(menu[0]).toMatchObject({ badge: '2', disabled: false })
    expect(menu.find((item) => item.id === 'pet')?.separatorBefore).toBe(true)
    const busy = pipMenu({ needs: 0, focusActive: true, napping: true })
    expect(busy[0]).toMatchObject({ badge: undefined, disabled: true })
    expect(busy.find((item) => item.id === 'focus')?.label).toBe('Stop the focus timer')
    expect(busy.find((item) => item.id === 'nap')?.label).toBe('Wake Pip up')
  })

  it('stands at the bottom of the pane inside the window, and skips a pane too small or hidden', () => {
    const rect = { left: 400, right: 800, bottom: 500, width: 400, height: 300 }
    expect(walkSpot(rect, { width: 1024, height: 728 }, 64)).toEqual({ x: 600, y: 494 })
    expect(walkSpot({ ...rect, left: 0, right: 40, width: 40 }, { width: 1024, height: 728 }, 64)).toBeNull()
    expect(walkSpot({ ...rect, bottom: 900 }, { width: 1024, height: 728 }, 64)?.y).toBe(720)
  })

  it('words the question from the prompt', () => {
    expect(askText('Bash', 'npm test', 'Tests')).toBe('Run npm test?')
    expect(askText('Edit', 'src/a.ts', 'Tests')).toBe('Change src/a.ts?')
    expect(askText('WebFetch', 'example.com', 'Tests')).toBe('WebFetch example.com?')
    expect(askText('Requested action', '', 'Platforms')).toBe('Platforms needs you')
  })

  it('nudges once at 80% and re-arms after the limit falls back', () => {
    expect(nudgeDue(79, false)).toEqual({ due: false, reset: false })
    expect(nudgeDue(80, false)).toEqual({ due: true, reset: false })
    expect(nudgeDue(95, true)).toEqual({ due: false, reset: false })
    expect(nudgeDue(40, true)).toEqual({ due: false, reset: true })
    expect(nudgeText('Claude', 80.2, 'Codex')).toBe('Claude is at 80% of its 5-hour limit. Switch this relay to Codex?')
  })

  it('follows the accent only when asked to', () => {
    expect(effectivePalette({ palette: 'lilac', matchAccent: false }, 'ember')).toBe('lilac')
    expect(effectivePalette({ palette: 'lilac', matchAccent: true }, 'ember')).toBe('peach')
    expect(effectivePalette({ palette: 'lilac', matchAccent: true }, undefined)).toBe('mint')
  })
})
