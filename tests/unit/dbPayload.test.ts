import { describe, expect, it } from 'vitest'
import { MAX_CELL_CHARS, MAX_RESULT_ROWS } from '../../src/shared/dbConnections'
import { capCell, finishResult } from '../../src/shared/dbPayload'

describe('finishResult', () => {
  it('stops at the row cap and reports that more existed', () => {
    const rows = Array.from({ length: MAX_RESULT_ROWS + 1 }, (_, i) => [i])
    const result = finishResult({ columns: ['n'], rows, ms: 3 })
    expect(result.rowCount).toBe(MAX_RESULT_ROWS)
    expect(result.truncated).toBe(true)
    expect(finishResult({ columns: ['n'], rows: rows.slice(0, 5), ms: 3 }).truncated).toBe(false)
  })

  it('cuts a long cell at 4 KB and shows binary as its size', () => {
    const result = finishResult({ columns: ['a', 'b'], rows: [['x'.repeat(MAX_CELL_CHARS * 2), new Uint8Array(10)]], ms: 1 })
    expect((result.rows[0][0] as string).length).toBe(MAX_CELL_CHARS + 1)
    expect(result.rows[0][1]).toBe('<binary 10 bytes>')
    expect(capCell('short')).toBe('short')
  })

  it('keeps the whole payload under 5 MB', () => {
    const big = 'y'.repeat(MAX_CELL_CHARS)
    const rows = Array.from({ length: 1000 }, () => Array.from({ length: 10 }, () => big))
    const result = finishResult({ columns: Array.from({ length: 10 }, (_, i) => 'c' + i), rows, ms: 1 })
    expect(result.truncated).toBe(true)
    expect(result.rowCount).toBeLessThan(1000)
    expect(JSON.stringify(result).length).toBeLessThan(5.2 * 1024 * 1024)
  })

  it('carries the affected count of a write', () => {
    expect(finishResult({ columns: [], rows: [], ms: 1, affected: 4 })).toMatchObject({ affected: 4, rowCount: 0 })
  })
})
