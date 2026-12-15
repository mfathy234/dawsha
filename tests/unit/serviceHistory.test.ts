import { describe, expect, it } from 'vitest'
import { graphCeiling, HistoryRing, linePath, seriesStats, ServiceHistory, sparkPoints } from '../../src/shared/serviceHistory'

describe('HistoryRing', () => {
  it('keeps only the newest samples once full', () => {
    const ring = new HistoryRing<number>(3)
    for (const n of [1, 2, 3, 4, 5]) ring.push(n)
    expect(ring.values()).toEqual([3, 4, 5])
    expect(ring.size).toBe(3)
  })

  it('rejects an empty capacity', () => {
    expect(() => new HistoryRing(0)).toThrow()
    expect(() => new HistoryRing(1.5)).toThrow()
  })
})

describe('ServiceHistory', () => {
  const read = (key: string, memoryMB: number, cpu: number | null = 0) => ({ key, memoryMB, cpu })

  it('records tracked series only and forgets the ones that left', () => {
    const history = new ServiceHistory()
    history.record(1000, [read('1-a', 100, 2), read('2-a', 50, null), read('3-a', 9, 1)], ['1-a', '2-a'])
    history.record(3000, [read('1-a', 110, 4)], ['1-a'])
    expect(history.window('1-a', 60, 3000).map((s) => s.memoryMB)).toEqual([100, 110])
    expect(history.window('2-a', 60, 3000)).toEqual([])
    expect(history.window('3-a', 60, 3000)).toEqual([])
  })

  it('starts a fresh series when the same pid restarts under a new key', () => {
    const history = new ServiceHistory()
    history.record(0, [read('9-100', 10)], ['9-100'])
    history.record(2000, [read('9-200', 20)], ['9-200'])
    expect(history.window('9-100', 60, 2000)).toEqual([])
    expect(history.window('9-200', 60, 2000)).toHaveLength(1)
  })

  it('windows by age', () => {
    const history = new ServiceHistory()
    for (let t = 0; t <= 100_000; t += 2000) history.record(t, [read('a', t / 1000)], ['a'])
    const last = history.window('a', 60, 100_000)
    expect(last[0].at).toBe(40_000)
    expect(last).toHaveLength(31)
  })

  it('keeps 150 fine points and 150 averaged ones, never more', () => {
    const history = new ServiceHistory()
    for (let i = 0; i < 1000; i++) history.record(i * 2000, [read('a', 1)], ['a'])
    const now = 999 * 2000
    expect(history.window('a', 300, now)).toHaveLength(150)
    expect(history.window('a', 900, now)).toHaveLength(150)
  })

  it('averages three samples into one coarse point', () => {
    const history = new ServiceHistory()
    history.record(0, [read('a', 10, 3)], ['a'])
    history.record(2000, [read('a', 20, 6)], ['a'])
    history.record(4000, [read('a', 30, null)], ['a'])
    expect(history.window('a', 900, 4000)).toEqual([{ at: 4000, memoryMB: 20, cpu: 4.5 }])
  })

  it('tracks at most 32 series', () => {
    const history = new ServiceHistory()
    const keys = Array.from({ length: 40 }, (_, i) => 'k' + i)
    history.record(0, keys.map((key) => read(key, 1)), keys)
    expect(keys.filter((key) => history.window(key, 60, 0).length)).toHaveLength(32)
  })
})

describe('graph maths', () => {
  it('summarises a series', () => {
    expect(seriesStats([])).toBeNull()
    expect(seriesStats([2, 8, 5])).toEqual({ latest: 5, peak: 8, average: 5 })
  })

  it('rounds the ceiling above the peak', () => {
    expect(graphCeiling(0, 10)).toBe(10)
    expect(graphCeiling(24, 10)).toBe(30)
  })

  it('puts the newest point on the right edge and zero on the floor', () => {
    const points = sparkPoints([0, 10], 100, 50, 10, 3)
    expect(points).toEqual([[50, 50], [100, 0]])
    expect(linePath(points)).toBe('M50 50 L100 0')
    expect(sparkPoints([], 100, 50, 10, 3)).toEqual([])
  })
})
