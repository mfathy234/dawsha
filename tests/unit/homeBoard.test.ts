import { describe, expect, it } from 'vitest'
import { axisLabels, axisPercent, dayAxis, dayBarState, dayFooter, layoutLanes, leadWindow, pipLine, prSteps, resetText, tokenHours, type DaySession } from '../../src/shared/homeBoard'
import { bumpPipStat, isBestCheerDay, pipStreak, pipToday, sanitizePipHistory } from '../../src/shared/companionStats'

const at = (hour: number, minute = 0): number => new Date(2026, 11, 17, hour, minute).getTime()
const midnight = at(0)
const session = (id: string, from: number, to: number, state: DaySession['state'] = 'done'): DaySession => ({ id, agent: 'claude', title: id, state, start: at(from), end: at(to) })

describe('your day', () => {
  it('spans 08 to 22 and widens for early or late sessions', () => {
    expect(dayAxis([session('a', 9, 12)], at(17, 30), midnight)).toEqual({ from: 8, to: 22 })
    expect(dayAxis([session('a', 6, 12)], at(17, 30), midnight).from).toBe(6)
    expect(dayAxis([session('a', 9, 12)], at(23, 10), midnight).to).toBe(24)
  })

  it('puts the now chip on the same axis as the bars and keeps hour chips clear of it', () => {
    const axis = { from: 8, to: 22 }
    expect(axisPercent(at(17, 30), midnight, axis)).toBeCloseTo(67.86, 1)
    const labels = axisLabels(axis, at(17, 30), midnight)
    expect(labels.find(label => label.now)?.text).toBe('17:30')
    expect(axisLabels(axis, at(16, 40), midnight).map(label => label.text)).not.toContain('16')
    expect(labels.map(label => label.text)).toEqual(['08', '10', '12', '14', '16', '17:30', '20', '22'])
  })

  it('shares a lane between sessions that do not overlap and keeps every bar wide enough for its chip', () => {
    const axis = { from: 8, to: 22 }
    const { lanes, hidden } = layoutLanes([session('a', 9, 11), session('b', 10, 12), session('c', 13, 14), session('d', 21, 22)], [], axis, midnight)
    expect(hidden).toBe(0)
    expect(lanes.map(lane => lane.bars.map(bar => bar.session.id))).toEqual([['a', 'c', 'd'], ['b']])
    for (const bar of lanes.flatMap(lane => lane.bars)) { expect(bar.width).toBeGreaterThanOrEqual(14); expect(bar.left + bar.width).toBeLessThanOrEqual(100.001) }
    expect(layoutLanes(Array.from({ length: 8 }, (_, i) => session(`s${i}`, 9, 12)), [], axis, midnight, 5).hidden).toBe(3)
  })

  it('shows scheduled runs at their time, or as an edge marker outside the axis', () => {
    const axis = { from: 8, to: 22 }
    const { lanes } = layoutLanes([session('a', 9, 11)], [{ id: 'n', title: 'Nightly', at: at(14) }, { id: 'm', title: 'Late', at: at(26) }], axis, midnight)
    expect(lanes[0].plans.map(plan => [plan.plan.id, plan.edge])).toEqual([['n', false], ['m', true]])
  })

  it('counts sessions, active time and waiting', () => {
    expect(dayFooter([session('a', 9, 11), session('b', 10, 12, 'needs')], at(17))).toEqual({ sessions: 2, activeMs: 4 * 3_600_000, waiting: 1 })
    expect(dayBarState('exited')).toBe('done')
    expect(dayBarState('needs')).toBe('needs')
  })
})

describe('limits, tokens, pull request and Pip', () => {
  it('leads with the open window closest to its cap and words resets', () => {
    const now = at(12)
    const windows = [{ key: 'a', label: '5h', percent: 40, resetsAt: at(15) }, { key: 'b', label: 'Week', percent: 90, resetsAt: at(11) }, { key: 'c', label: 'Sonnet', percent: 20, resetsAt: null }]
    expect(leadWindow(windows, now)?.label).toBe('5h')
    expect(leadWindow([windows[1]], now)?.label).toBe('Week')
    expect(leadWindow([], now)).toBeNull()
    expect(resetText(at(15), now)).toBe('15:00')
    expect(resetText(at(11), now)).toBe('reset')
    expect(resetText(null, now)).toBe('')
  })

  it('charts the hours from the first with tokens to now', () => {
    const perHour = Array.from({ length: 24 }, (_, hour) => (hour >= 9 && hour <= 12 ? 100 : 0))
    const bars = tokenHours(perHour, 12)
    expect(bars[0].hour).toBe(7)
    expect(bars.at(-1)).toMatchObject({ hour: 13, now: false })
    expect(bars.filter(bar => bar.now)).toHaveLength(1)
    expect(tokenHours(Array(24).fill(0), 3).length).toBeGreaterThanOrEqual(6)
  })

  it('reads a pull request as checks, review and merge', () => {
    expect(prSteps({ state: 'OPEN', failedCount: 0, pending: 2, reviewDecision: '' })).toEqual({ checks: 'active', review: 'todo', merge: 'todo' })
    expect(prSteps({ state: 'OPEN', failedCount: 1, pending: 0, reviewDecision: '' }).checks).toBe('fail')
    expect(prSteps({ state: 'OPEN', failedCount: 0, pending: 0, reviewDecision: 'APPROVED' })).toEqual({ checks: 'ok', review: 'ok', merge: 'active' })
    expect(prSteps({ state: 'MERGED', failedCount: 0, pending: 0, reviewDecision: '' })).toEqual({ checks: 'ok', review: 'ok', merge: 'ok' })
  })

  it('has Pip talk about the most urgent session and link to it', () => {
    const one = [{ title: 'Platforms', paneId: 'p1' }]
    expect(pipLine({ needs: one, working: [], done: [], total: 1 })).toEqual({ text: 'Platforms needs you.', paneId: 'p1' })
    expect(pipLine({ needs: [], working: [...one, { title: 'B', paneId: 'p2' }], done: [], total: 2 }).text).toBe('2 agents are on it. I am watching.')
    expect(pipLine({ needs: [], working: [], done: one, total: 1 }).paneId).toBe('p1')
    expect(pipLine({ needs: [], working: [], done: [], total: 0 })).toEqual({ text: 'Nothing running. Nap time.', paneId: null })
  })
})

describe('Pip counters', () => {
  const now = at(12)
  it('counts per day and reads today, the streak and the best day', () => {
    let history = bumpPipStat({}, 'cheers', now)
    history = bumpPipStat(bumpPipStat(history, 'pets', now), 'naps', now)
    expect(pipToday(history, now)).toEqual({ cheers: 1, pets: 1, naps: 1 })
    expect(isBestCheerDay(history, now)).toBe(true)
    const day = 86_400_000
    history = bumpPipStat(bumpPipStat(history, 'pets', now - day), 'cheers', now - 2 * day)
    expect(pipStreak(history, now)).toBe(3)
    expect(pipStreak(history, now + 2 * day)).toBe(0)
    expect(isBestCheerDay(bumpPipStat(history, 'cheers', now - day), now)).toBe(true)
    expect(isBestCheerDay(bumpPipStat(bumpPipStat(history, 'cheers', now - day), 'cheers', now - day), now)).toBe(false)
  })

  it('keeps the newest 30 days and drops broken entries', () => {
    const raw = Object.fromEntries(Array.from({ length: 40 }, (_, i) => [`2026-10-${String(i + 1).padStart(2, '0')}`, { cheers: i }]))
    const history = sanitizePipHistory({ ...raw, nope: { cheers: 1 }, '2026-11-01': 'x' })
    expect(Object.keys(history)).toHaveLength(30)
    expect(history['2026-10-01']).toBeUndefined()
    expect(history['2026-10-40']).toBeDefined()
    expect(sanitizePipHistory(null)).toEqual({})
  })
})
