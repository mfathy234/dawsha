import { describe, expect, it } from 'vitest'
import { dailyActiveMs, dayBounds, dayKeyOf, daySummary, formatSpan, hourlyMinutes, projectShares, sanitizeHomeNotes, setHomeNote, standupText, streakDays, trendText } from '../../src/shared/homeStats'

const MIN = 60_000
const HOUR = 60 * MIN
const day = new Date(2026, 11, 14).getTime()
const at = (hours: number, minutes = 0): number => day + hours * HOUR + minutes * MIN

describe('home stats', () => {
  it('counts active minutes per hour, capped at 60, cut at now', () => {
    const items = [
      { startedAt: at(9), endedAt: at(11), spans: [[at(9, 15), at(9, 45)], [at(10, 50), at(11, 20)]] as [number, number][] },
      { startedAt: at(10), endedAt: at(11), spans: [[at(10), at(11)]] as [number, number][] }
    ]
    const minutes = hourlyMinutes(items, day, at(11, 10))
    expect(minutes[9]).toBe(30)
    expect(minutes[10]).toBe(60)
    expect(minutes[11]).toBe(10)
    expect(minutes[12]).toBe(0)
  })

  it('sums each day of a week and finds the streak', () => {
    const monday = new Date(2026, 11, 7).getTime()
    const item = (d: number, hours: number) => ({ startedAt: monday + d * 24 * HOUR + 9 * HOUR, endedAt: monday + d * 24 * HOUR + (9 + hours) * HOUR })
    const daily = dailyActiveMs([item(0, 1), item(2, 2), item(3, 1)], monday, 7, monday + 4 * 24 * HOUR + 8 * HOUR)
    expect(daily.map(ms => ms / HOUR)).toEqual([1, 0, 2, 1, 0, 0, 0])
    expect(streakDays(daily, 4)).toBe(2)
    expect(streakDays(daily, 3)).toBe(2)
    expect(streakDays([0, 0, 0], 2)).toBe(0)
  })

  it('splits time by project and folds the tail into Other', () => {
    const rows = ['a', 'b', 'a', 'c', 'd', 'e', 'f'].map((project, index) => ({ project, activeMs: (index + 1) * MIN }))
    const shares = projectShares(rows, 4)
    expect(shares.map(share => share.label)).toEqual(['f', 'e', 'd', 'Other'])
    expect(shares[3].ms).toBe((1 + 3 + 2 + 4) * MIN)
    expect(projectShares([{ project: 'x', activeMs: 0 }])).toEqual([])
  })

  it('formats spans and trends', () => {
    expect(formatSpan(45 * MIN)).toBe('45m')
    expect(formatSpan(3 * HOUR + 5 * MIN)).toBe('3h 05m')
    expect(trendText(150, 100)).toEqual({ text: '+50%', up: true })
    expect(trendText(80, 100)).toEqual({ text: '−20%', up: false })
    expect(trendText(80, 0)).toBeNull()
  })

  it('finds the first and last active moment of the day', () => {
    expect(dayBounds([{ startedAt: at(-2), endedAt: at(9) }, { startedAt: at(13), endedAt: at(15), spans: [[at(13), at(14)]] }], day, at(16)))
      .toEqual({ first: day, last: at(14) })
    expect(dayBounds([], day, at(16))).toEqual({ first: null, last: null })
  })

  it('writes the day in plain sentences', () => {
    expect(daySummary({ totalMs: 0, sessions: 0, projects: [], files: 0, added: 0, removed: 0, costUsd: null, firstAt: null, lastAt: null, needs: 0, working: 0 })[0]).toMatch(/Nothing recorded yet/)
    const lines = daySummary({ totalMs: 2 * HOUR, sessions: 3, projects: [{ key: 'a', label: 'Api', ms: 1.5 * HOUR }, { key: 'b', label: 'Web', ms: 0.5 * HOUR }],
      files: 4, added: 120, removed: 30, costUsd: 2.5, firstAt: at(9), lastAt: at(12), needs: 1, working: 0 })
    expect(lines[0]).toBe('You worked 2h 00m across 2 projects over 3 sessions.')
    expect(lines).toContain('Most of it went to Api (75%).')
    expect(lines).toContain('You committed 4 files, +120 −30 lines.')
    expect(lines).toContain('Agents cost $2.50 so far.')
    expect(lines.at(-1)).toBe('1 session is waiting on you.')
  })

  it('builds a standup with yesterday, today and notes', () => {
    const text = standupText({ yesterday: [], today: [{ title: 'Fix login', project: 'Api', ms: 40 * MIN }], notes: 'Waiting on design\n- review PR', needs: 0 })
    expect(text).toBe(['Yesterday', '- Nothing recorded', '', 'Today', '- Fix login (Api, 40m)', '', 'Blockers / notes', '- Waiting on design\n- review PR'].join('\n'))
    expect(standupText({ yesterday: [], today: [], notes: '', needs: 2 })).toMatch(/- 2 sessions waiting on me$/)
  })

  it('keeps daily notes by day, newest 60, and drops empty ones', () => {
    expect(dayKeyOf(at(15))).toBe('2026-12-14')
    const many = Object.fromEntries(Array.from({ length: 70 }, (_, i) => [dayKeyOf(day - i * 24 * HOUR), `note ${i}`]))
    const kept = sanitizeHomeNotes({ ...many, bad: 'x', '2026-01-01': '   ' })
    expect(Object.keys(kept)).toHaveLength(60)
    expect(kept['2026-12-14']).toBe('note 0')
    expect(setHomeNote({ '2026-12-14': 'a' }, '2026-12-14', '  ')).toEqual({})
    expect(setHomeNote({}, '2026-12-14', 'today')).toEqual({ '2026-12-14': 'today' })
  })
})
