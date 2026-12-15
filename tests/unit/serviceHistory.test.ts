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
  it('records tracked processes only and forgets the ones that left', () => {
    const history = new ServiceHistory()
    const procs = [{ pid: 1, memoryMB: 100, cpu: 2 }, { pid: 2, memoryMB: 50, cpu: null }, { pid: 3, memoryMB: 9, cpu: 1 }]
    history.record(1000, procs, [1, 2])
    history.record(3000, [{ pid: 1, memoryMB: 110, cpu: 4 }], [1])
    expect(history.window(1, 60, 3000).map((s) => s.memoryMB)).toEqual([100, 110])
    expect(history.window(2, 60, 3000)).toEqual([])
    expect(history.window(3, 60, 3000)).toEqual([])
  })

  it('windows by age', () => {
    const history = new ServiceHistory()
    for (let t = 0; t <= 100_000; t += 2000) history.record(t, [{ pid: 1, memoryMB: t / 1000, cpu: 0 }], [1])
    const last = history.window(1, 60, 100_000)
    expect(last[0].at).toBe(40_000)
    expect(last).toHaveLength(31)
  })

  it('caps one process at fifteen minutes of samples', () => {
    const history = new ServiceHistory()
    for (let i = 0; i < 600; i++) history.record(i * 2000, [{ pid: 1, memoryMB: 1, cpu: 0 }], [1])
    expect(history.window(1, 100_000, 600 * 2000)).toHaveLength(450)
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
