import { describe, expect, it } from 'vitest'
import { computeTextDiff, convertEncoding, describeCron, evaluateRegex, parseTimestamp, REGEX_MAX_MATCHES } from '../../src/shared/devTools'

describe('evaluateRegex', () => {
  it('reports an invalid pattern', () => {
    const r = evaluateRegex('(', 'g', 'x')
    expect(r.ok).toBe(false)
  })
  it('finds matches with spans and groups', () => {
    const r = evaluateRegex('(?<k>\\w)=(\\d)', 'g', 'a=1 b=2')
    if (!r.ok) throw new Error(r.error)
    expect(r.matches).toHaveLength(2)
    expect(r.matches[1]).toMatchObject({ start: 4, end: 7, match: 'b=2', groups: ['b', '2'], namedGroups: { k: 'b' } })
  })
  it('never loops forever on zero-length matches', () => {
    const r = evaluateRegex('a*', 'g', 'baab')
    if (!r.ok) throw new Error(r.error)
    expect(r.matches.length).toBeLessThan(10)
    expect(r.matches.map((m) => m.match)).toContain('aa')
  })
  it('caps the number of matches', () => {
    const r = evaluateRegex('a', 'g', 'a'.repeat(REGEX_MAX_MATCHES + 50))
    if (!r.ok) throw new Error(r.error)
    expect(r.matches).toHaveLength(REGEX_MAX_MATCHES)
    expect(r.truncated).toBe(true)
  })
  it('returns only the first match without the g flag', () => {
    const r = evaluateRegex('a', '', 'aaa')
    if (!r.ok) throw new Error(r.error)
    expect(r.matches).toHaveLength(1)
  })
  it('previews a replacement', () => {
    const r = evaluateRegex('(\\d+)', 'g', 'a1 b22', '<$1>')
    if (!r.ok) throw new Error(r.error)
    expect(r.replaced).toBe('a<1> b<22>')
  })
  it('treats an empty pattern as no matches', () => {
    const r = evaluateRegex('', 'g', 'abc')
    if (!r.ok) throw new Error(r.error)
    expect(r.matches).toEqual([])
  })
})

describe('computeTextDiff', () => {
  it('counts added, removed and unchanged lines', () => {
    const r = computeTextDiff('a\nb\nc', 'a\nx\nc\nd')
    expect(r).toMatchObject({ added: 2, removed: 1, unchanged: 2 })
    expect(r.hunks.length).toBe(1)
  })
  it('ignores whitespace and case on request', () => {
    expect(computeTextDiff('Hello  World', 'hello world').added).toBe(1)
    const r = computeTextDiff('Hello  World', 'hello world', { ignoreWhitespace: true, ignoreCase: true })
    expect(r).toMatchObject({ added: 0, removed: 0, unchanged: 1 })
  })
  it('handles empty sides', () => {
    expect(computeTextDiff('', '')).toMatchObject({ added: 0, removed: 0, unchanged: 0 })
    expect(computeTextDiff('', 'a\nb').added).toBe(2)
  })
})

describe('parseTimestamp', () => {
  const now = Date.UTC(2026, 11, 17, 12, 0, 0)
  it('reads unix seconds', () => {
    const r = parseTimestamp('1700000000', now)
    if (!r.ok) throw new Error(r.error)
    expect(r.iso).toBe('2023-11-14T22:13:20.000Z')
    expect(r.detected).toBe('seconds')
  })
  it('reads unix milliseconds', () => {
    const r = parseTimestamp('1700000000000', now)
    if (!r.ok) throw new Error(r.error)
    expect(r.seconds).toBe(1700000000)
    expect(r.detected).toBe('milliseconds')
  })
  it('reads ISO strings and now', () => {
    const r = parseTimestamp('2026-12-17T12:00:00Z', now)
    if (!r.ok) throw new Error(r.error)
    expect(r.relative).toBe('now')
    expect(parseTimestamp('now', now).ok).toBe(true)
  })
  it('rejects garbage and out-of-range values', () => {
    expect(parseTimestamp('', now).ok).toBe(false)
    expect(parseTimestamp('not a date', now).ok).toBe(false)
    expect(parseTimestamp('99999999999999999999', now).ok).toBe(false)
  })
})

describe('describeCron', () => {
  const from = new Date(Date.UTC(2026, 0, 1, 0, 0, 0))
  it('lists the next runs', () => {
    const r = describeCron('*/15 * * * *', from, 3)
    if (!r.ok) throw new Error(r.error)
    expect(r.runs.map((x) => x.iso)).toEqual(['2026-01-01T00:15:00.000Z', '2026-01-01T00:30:00.000Z', '2026-01-01T00:45:00.000Z'])
    expect(r.description).toBe('Every 15 minutes (UTC)')
  })
  it('handles daily and weekday schedules', () => {
    const daily = describeCron('30 9 * * *', from, 1)
    if (!daily.ok) throw new Error(daily.error)
    expect(daily.runs[0].iso).toBe('2026-01-01T09:30:00.000Z')
    const monday = describeCron('0 0 * * 1', from, 1)
    if (!monday.ok) throw new Error(monday.error)
    expect(monday.runs[0].iso).toBe('2026-01-05T00:00:00.000Z')
  })
  it('rejects bad field counts and values', () => {
    expect(describeCron('* * * *', from).ok).toBe(false)
    expect(describeCron('61 * * * *', from).ok).toBe(false)
    expect(describeCron('', from).ok).toBe(false)
  })
  it('fails fast on impossible dates', () => {
    const r = describeCron('0 0 31 2 *', from)
    expect(r.ok).toBe(false)
    expect(describeCron('0 0 30 2 *', from).ok).toBe(false)
  })
})

describe('convertEncoding', () => {
  const text = 'héllo ✓ 世界'
  it.each(['base64', 'base64url', 'hex', 'url'] as const)('round-trips %s with UTF-8', (mode) => {
    const enc = convertEncoding(mode, 'encode', text)
    if (!enc.ok) throw new Error(enc.error)
    const dec = convertEncoding(mode, 'decode', enc.output)
    expect(dec).toEqual({ ok: true, output: text })
  })
  it('uses the URL-safe alphabet without padding', () => {
    const r = convertEncoding('base64url', 'encode', '??>>')
    expect(r).toEqual({ ok: true, output: 'Pz8-Pg' })
  })
  it('reports clear decode errors', () => {
    expect(convertEncoding('hex', 'decode', 'abc').ok).toBe(false)
    expect(convertEncoding('hex', 'decode', 'zz').ok).toBe(false)
    expect(convertEncoding('base64', 'decode', '@@@').ok).toBe(false)
    expect(convertEncoding('url', 'decode', '%E0%A4%A').ok).toBe(false)
    expect(convertEncoding('base64', 'decode', '/w==').ok).toBe(false)
  })
})
