import { describe, expect, it } from 'vitest'
import { sampleEvery } from '../perf/baseline/sampler'

function fakeClock() {
  let t = 1000
  return { now: () => t, sleep: async (ms: number) => { t += ms }, advance: (ms: number) => { t += ms } }
}

describe('sampleEvery', () => {
  it('samples at 0 and every interval up to and including the duration', async () => {
    const clock = fakeClock()
    let n = 0
    const result = await sampleEvery(async () => ++n, { intervalMs: 100, durationMs: 300, now: clock.now, sleep: clock.sleep })
    expect(result.samples).toEqual([
      { atMs: 0, value: 1 }, { atMs: 100, value: 2 }, { atMs: 200, value: 3 }, { atMs: 300, value: 4 }
    ])
    expect(result.errors).toEqual([])
  })
  it('keeps the schedule when a read is slow', async () => {
    const clock = fakeClock()
    const result = await sampleEvery(async () => { clock.advance(30); return 'x' }, { intervalMs: 100, durationMs: 200, now: clock.now, sleep: clock.sleep })
    expect(result.samples.map((s) => s.atMs)).toEqual([0, 100, 200])
  })
  it('records failed reads and continues', async () => {
    const clock = fakeClock()
    let n = 0
    const result = await sampleEvery(async () => { n += 1; if (n === 2) throw new Error('gone'); return n }, { intervalMs: 50, durationMs: 100, now: clock.now, sleep: clock.sleep })
    expect(result.samples).toEqual([{ atMs: 0, value: 1 }, { atMs: 100, value: 3 }])
    expect(result.errors).toEqual([{ atMs: 50, message: 'gone' }])
  })
  it('rejects a non-positive interval or negative duration', async () => {
    await expect(sampleEvery(async () => 1, { intervalMs: 0, durationMs: 10 })).rejects.toThrow(RangeError)
    await expect(sampleEvery(async () => 1, { intervalMs: 10, durationMs: -1 })).rejects.toThrow(RangeError)
  })
})
