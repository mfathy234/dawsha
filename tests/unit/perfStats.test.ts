import { describe, expect, it } from 'vitest'
import { bytesToMiB, percentile, summarize } from '../perf/baseline/stats'

describe('percentile (nearest rank)', () => {
  it('picks the nearest-rank value without mutating input', () => {
    const values = [15, 20, 35, 40, 50]
    expect(percentile(values, 30)).toBe(20)
    expect(percentile(values, 40)).toBe(20)
    expect(percentile(values, 50)).toBe(35)
    expect(percentile(values, 100)).toBe(50)
    expect(percentile(values, 0)).toBe(15)
    expect(values).toEqual([15, 20, 35, 40, 50])
  })
  it('sorts unsorted input numerically', () => {
    expect(percentile([100, 9, 20], 50)).toBe(20)
  })
  it('rejects empty input and out-of-range p', () => {
    expect(() => percentile([], 50)).toThrow(RangeError)
    expect(() => percentile([1], -1)).toThrow(RangeError)
    expect(() => percentile([1], 101)).toThrow(RangeError)
    expect(() => percentile([1], Number.NaN)).toThrow(RangeError)
  })
})

describe('summarize', () => {
  it('reports count, min, max, mean, p50, p95', () => {
    const values = Array.from({ length: 20 }, (_, i) => i + 1)
    expect(summarize(values)).toEqual({ count: 20, min: 1, max: 20, mean: 10.5, p50: 10, p95: 19 })
  })
  it('rejects empty input', () => {
    expect(() => summarize([])).toThrow(RangeError)
  })
})

describe('bytesToMiB', () => {
  it('rounds to the given digits, one by default', () => {
    expect(bytesToMiB(152_890_826)).toBe(145.8)
    expect(bytesToMiB(1_048_576, 3)).toBe(1)
    expect(bytesToMiB(1_572_864, 0)).toBe(2)
  })
})
