import { afterEach, describe, expect, it, vi } from 'vitest'
import { HIDDEN_POLL_MS, nextDelay, startPollLoop } from '../../src/main/watchBackoff'

afterEach(() => vi.useRealTimers())

describe('watch back-off', () => {
  it('keeps the base delay while visible and slows down while hidden', () => {
    expect(nextDelay(2000, true)).toBe(2000)
    expect(nextDelay(2000, false)).toBe(HIDDEN_POLL_MS)
    expect(nextDelay(20000, false)).toBe(20000)
  })

  it('never overlaps runs and follows the window visibility', async () => {
    vi.useFakeTimers()
    let visible = true
    let active = 0
    let peak = 0
    let runs = 0
    const loop = startPollLoop(async () => {
      active += 1; peak = Math.max(peak, active); runs += 1
      await new Promise((resolve) => setTimeout(resolve, 5000))
      active -= 1
    }, 1000, () => visible)
    await vi.advanceTimersByTimeAsync(5000)
    expect(runs).toBe(1)
    visible = false
    await vi.advanceTimersByTimeAsync(1000)
    expect(runs).toBe(2)
    await vi.advanceTimersByTimeAsync(5000 + HIDDEN_POLL_MS - 1)
    expect(runs).toBe(2)
    await vi.advanceTimersByTimeAsync(1)
    expect(runs).toBe(3)
    expect(peak).toBe(1)
    loop.stop()
  })

  it('stops', async () => {
    vi.useFakeTimers()
    let runs = 0
    const loop = startPollLoop(async () => { runs += 1 }, 1000)
    await vi.advanceTimersByTimeAsync(0)
    loop.stop()
    await vi.advanceTimersByTimeAsync(10000)
    expect(runs).toBe(1)
  })
})
