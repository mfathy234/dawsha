import { describe, expect, it } from 'vitest'
import { compareScreens, formatMismatches } from '../perf/replay/compare'

const screen = (lines: string[], row = 0, col = 0) => ({ lines, cursor: { row, col } })

describe('compareScreens', () => {
  it('matches equal screens, ignoring trailing spaces and missing blank lines', () => {
    expect(compareScreens(screen(['abc', '', '']), screen(['abc   ']))).toEqual([])
  })
  it('reports the first differing column in code points', () => {
    expect(compareScreens(screen(['مرحبا x']), screen(['مرحبا y']))).toEqual([
      { kind: 'line', row: 0, col: 6, expected: 'مرحبا x', actual: 'مرحبا y' }
    ])
  })
  it('reports extra or missing lines as line mismatches', () => {
    expect(compareScreens(screen(['a']), screen(['a', 'b']))).toEqual([
      { kind: 'line', row: 1, col: 0, expected: '', actual: 'b' }
    ])
  })
  it('reports a cursor mismatch after line mismatches', () => {
    expect(compareScreens(screen(['a'], 0, 1), screen(['b'], 2, 3))).toEqual([
      { kind: 'line', row: 0, col: 0, expected: 'a', actual: 'b' },
      { kind: 'cursor', expected: { row: 0, col: 1 }, actual: { row: 2, col: 3 } }
    ])
  })
})

describe('formatMismatches', () => {
  it('prints one line per mismatch, or "screens match"', () => {
    expect(formatMismatches([])).toBe('screens match')
    expect(formatMismatches([
      { kind: 'line', row: 3, col: 2, expected: 'ab', actual: 'ac' },
      { kind: 'cursor', expected: { row: 0, col: 1 }, actual: { row: 2, col: 3 } }
    ])).toBe('row 3 col 2: expected "ab" got "ac"\ncursor: expected 0,1 got 2,3')
  })
})
