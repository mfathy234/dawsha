import { describe, expect, it } from 'vitest'
import { OVERSCAN, ROW_HEIGHT, rowWindow, scrollToRow } from '../../src/renderer/files/treeWindow'

describe('rowWindow', () => {
  it('draws only the rows in view plus the overscan', () => {
    const win = rowWindow(0, 280, 10000)
    expect(win.first).toBe(0)
    expect(win.last).toBe(Math.ceil(280 / ROW_HEIGHT) + OVERSCAN)
  })

  it('moves with the scroll position and stays inside the list', () => {
    const win = rowWindow(ROW_HEIGHT * 500, 280, 10000)
    expect(win.first).toBe(500 - OVERSCAN)
    expect(win.last).toBe(500 + 10 + OVERSCAN)
    expect(rowWindow(1e9, 280, 100)).toEqual({ first: 100 - Math.ceil(280 / ROW_HEIGHT) - OVERSCAN, last: 100 })
  })

  it('is empty for an empty list and never negative', () => {
    expect(rowWindow(0, 300, 0)).toEqual({ first: 0, last: 0 })
    expect(rowWindow(-50, 300, 3)).toEqual({ first: 0, last: 3 })
  })

  it('keeps the drawn rows small however long the list is', () => {
    const win = rowWindow(ROW_HEIGHT * 20000, 700, 50000)
    expect(win.last - win.first).toBeLessThan(60)
  })
})

describe('scrollToRow', () => {
  it('scrolls the least that shows the row', () => {
    expect(scrollToRow(5, 0, 280)).toBe(0)
    expect(scrollToRow(20, 0, 280)).toBe(21 * ROW_HEIGHT - 280)
    expect(scrollToRow(2, 300, 280)).toBe(2 * ROW_HEIGHT)
  })
})
