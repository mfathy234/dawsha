import { describe, expect, it } from 'vitest'
import { cellText, compareCells, prettyValue, rowAsJson } from '../../src/renderer/services/gridData'

describe('compareCells', () => {
  it('orders numbers numerically, text naturally and NULL last', () => {
    const cells = [10, null, 2, 33]
    expect([...cells].sort(compareCells)).toEqual([2, 10, 33, null])
    expect(['item 10', 'item 2', null, 'Item 1'].sort(compareCells)).toEqual(['Item 1', 'item 2', 'item 10', null])
    expect(compareCells(null, null)).toBe(0)
  })
})

describe('cell text and JSON', () => {
  it('copies NULL as empty and builds a row object', () => {
    expect(cellText(null)).toBe('')
    expect(cellText(4.5)).toBe('4.5')
    expect(cellText(526.3199999999999)).toBe('526.32')
    expect(cellText(0.1 + 0.2)).toBe('0.3')
    expect(cellText(12345678901234567)).toBe('12345678901234568')
    expect(JSON.parse(rowAsJson(['id', 'note'], [1, null]))).toEqual({ id: 1, note: null })
  })

  it('indents JSON values and leaves other text alone', () => {
    expect(prettyValue('{"a":1}')).toEqual({ text: '{\n  "a": 1\n}', json: true })
    expect(prettyValue('{not json}')).toEqual({ text: '{not json}', json: false })
    expect(prettyValue(null)).toEqual({ text: 'NULL', json: false })
  })
})
