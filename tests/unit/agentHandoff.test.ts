import { describe, expect, it } from 'vitest'
import { parseHttpRow, profilerPromptFor, rowCanAsk, rowsForAgent, formatDbSchemaPrompt, formatProfilerPrompt, formatServiceDebugPrompt, HANDOFF_COLUMNS, HANDOFF_LINE_CHARS, HANDOFF_LOG_LINES, HANDOFF_ROWS, tailLines } from '../../src/shared/agentHandoff'

describe('formatServiceDebugPrompt', () => {
  it('names the service, request and masked log tail', () => {
    const text = formatServiceDebugPrompt({ service: 'Api', port: 5001, project: 'Shop', request: { method: 'GET', path: '/orders/7', status: 500, ms: 412.4 }, logs: ['\x1b[31mERROR boom\x1b[0m', 'Authorization: Bearer abc123def456', 'password=hunter2'] })
    expect(text).toContain('the service Api on port 5001 in Shop')
    expect(text).toContain('GET /orders/7 returned 500 in 412 ms')
    expect(text).toContain('ERROR boom')
    expect(text).not.toContain('\x1b')
    expect(text).not.toContain('abc123def456')
    expect(text).not.toContain('hunter2')
    expect(text).toContain('[masked]')
  })
  it('keeps only the last lines and caps their length', () => {
    const logs = Array.from({ length: 100 }, (_, i) => `line ${i}`)
    const lines = tailLines(logs)
    expect(lines).toHaveLength(HANDOFF_LOG_LINES)
    expect(lines[lines.length - 1]).toBe('line 99')
    expect(tailLines(['x'.repeat(HANDOFF_LINE_CHARS * 3)])[0].length).toBeLessThanOrEqual(HANDOFF_LINE_CHARS)
  })
  it('drops blank lines and the log block when there are none', () => {
    const text = formatServiceDebugPrompt({ service: 'Api', container: 'db-1', logs: ['', '  '] })
    expect(text).toContain('the container db-1')
    expect(text).not.toContain('```')
  })
})

describe('formatDbSchemaPrompt', () => {
  const columns = [{ name: 'id', type: 'int', nullable: false, primary: true }, { name: 'email', type: 'text', nullable: true, primary: false }]
  it('lists the columns with keys and nullability', () => {
    const text = formatDbSchemaPrompt({ engine: 'PostgreSQL', database: 'shop', schema: 'public', table: 'users', columns })
    expect(text).toContain('PostgreSQL table shop.public.users')
    expect(text).toContain('- id: int, primary key, not null')
    expect(text).toContain('- email: text, nullable')
  })
  it('caps the columns and masks secrets in the note', () => {
    const many = Array.from({ length: HANDOFF_COLUMNS + 5 }, (_, i) => ({ name: `c${i}`, type: 'int', nullable: true, primary: false }))
    const text = formatDbSchemaPrompt({ engine: 'MySQL', table: 't', columns: many, note: 'connect failed token=abcd1234' })
    expect(text).toContain('… and 5 more')
    expect(text).not.toContain('abcd1234')
  })
})

describe('formatProfilerPrompt', () => {
  it('summarises CPU hot spots, capped', () => {
    const hotspots = Array.from({ length: 30 }, (_, i) => ({ name: `M${i}`, selfPercent: 30 - i, totalPercent: 40 - i, source: i === 0 ? 'src/A.cs:12' : undefined }))
    const text = formatProfilerPrompt({ kind: 'cpu', target: 'Api', hotspots })
    expect(text).toContain('1. M0: self 30.0%, total 40.0% (src/A.cs:12)')
    expect(text.split('\n').filter((l) => /^\d+\. /.test(l))).toHaveLength(HANDOFF_ROWS)
  })
  it('summarises heap growth', () => {
    const text = formatProfilerPrompt({ kind: 'heap', target: 'Api', totalDelta: 5 * 1048576, growth: [{ type: 'System.String', sizeDelta: 2097152, countDelta: 1500 }] })
    expect(text).toContain('+5.0 MB overall')
    expect(text).toContain('1. System.String: +2.0 MB, +1,500 objects')
  })
})

describe('service rows', () => {
  it('parses a live request row', () => {
    expect(parseHttpRow('12:00:01.123 ERROR GET /orders/7  500')).toEqual({ method: 'GET', path: '/orders/7', status: 500 })
    expect(parseHttpRow('just a log line')).toBeNull()
  })
  it('prefers problems and offers Ask on problems and requests only', () => {
    const rows = [{ name: 'a', level: 'info', message: 'ok' }, { name: 'a', level: 'error', message: 'bad' }]
    expect(rowsForAgent(rows)).toEqual([rows[1]])
    expect(rowsForAgent([rows[0]])).toEqual([rows[0]])
    expect(rowCanAsk(rows[0])).toBe(false)
    expect(rowCanAsk(rows[1])).toBe(true)
    expect(rowCanAsk({ name: 'a', level: 'info', message: '12:00:01.123 INFO GET /x  200' })).toBe(true)
  })
})

describe('profilerPromptFor', () => {
  const flame = { hot: [{ name: 'A', kind: 0, self: 50, total: 80 }, { name: 'B', kind: 1, self: 10, total: 20 }], totalMs: 100 } as never
  it('builds a CPU prompt sorted by self time', () => {
    const text = profilerPromptFor('hot', 'Api', flame, null) ?? ''
    expect(text.indexOf('A: self 50.0%')).toBeLessThan(text.indexOf('B: self 10.0%'))
  })
  it('builds a heap prompt from growing types only', () => {
    const diff = { bytesDelta: 100, objectsAdded: 3, rows: [{ name: 'Grew', countBefore: 0, countAfter: 3, countDelta: 3, bytesBefore: 0, bytesAfter: 100, bytesDelta: 100 }, { name: 'Shrank', countBefore: 3, countAfter: 0, countDelta: -3, bytesBefore: 100, bytesAfter: 0, bytesDelta: -100 }] }
    const text = profilerPromptFor('heap', 'Api', null, diff) ?? ''
    expect(text).toContain('Grew')
    expect(text).not.toContain('Shrank')
  })
  it('returns null with nothing loaded', () => {
    expect(profilerPromptFor('hot', 'Api', null, null)).toBeNull()
    expect(profilerPromptFor('heap', 'Api', null, null)).toBeNull()
    expect(profilerPromptFor('counters', 'Api', flame, null)).toBeNull()
  })
})
