import { describe, expect, it } from 'vitest'
import { columnWidths, ROW_HEIGHT, visibleRange } from '../../src/renderer/services/resultGrid'

describe('visibleRange', () => {
  it('builds only the rows on screen plus a few more', () => {
    const { start, end } = visibleRange(0, 300, 1000)
    expect(start).toBe(0)
    expect(end).toBeLessThan(25)
  })

  it('follows the scroll position and stops at the last row', () => {
    const middle = visibleRange(ROW_HEIGHT * 500, 300, 1000)
    expect(middle.start).toBeGreaterThan(480)
    expect(middle.end - middle.start).toBeLessThan(30)
    expect(visibleRange(ROW_HEIGHT * 990, 300, 1000).end).toBe(1000)
    expect(visibleRange(0, 300, 0)).toEqual({ start: 0, end: 0 })
  })
})

describe('columnWidths', () => {
  it('sizes from the header and the first 100 rows only, within bounds', () => {
    const rows = Array.from({ length: 200 }, (_, i) => [1, i === 150 ? 'x'.repeat(500) : 'abc', 'a long cell value here'])
    const widths = columnWidths(['id', 'name', 'description'], rows)
    expect(widths[0]).toBe(80)
    expect(widths[1]).toBe(80)
    expect(widths[2]).toBeGreaterThan(widths[0])
    expect(columnWidths(['c'], [['x'.repeat(500)]])[0]).toBe(320)
  })
})
