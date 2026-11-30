import { describe, expect, it, vi } from 'vitest'

vi.mock('../../src/renderer/api', () => ({ api: {} }))
vi.mock('../../src/renderer/state', () => ({ store: { state: {} } }))

const { frameTiming } = await import('../../src/renderer/slowReport')

const frame = (startTime: number, duration: number, styleAndLayoutStart: number, scripts: number[]) =>
  ({ name: 'long-animation-frame', entryType: 'long-animation-frame', startTime, duration, styleAndLayoutStart, scripts: scripts.map((d) => ({ duration: d })), toJSON: () => ({}) })

describe('frame timing for a slow task', () => {
  it('splits the frame that held the task into style and layout, and scripts', () => {
    const frames = [frame(0, 100, 90, [80]), frame(1000, 18_500, 1100, [40, 60])]
    expect(frameTiming(frames, 1000, 19_400)).toEqual({ styleAndLayoutMs: 18_400, scriptMs: 100 })
  })

  it('reports nothing when no frame overlaps the task', () => {
    expect(frameTiming([frame(0, 100, 90, [80])], 5000, 6000)).toBeUndefined()
  })
})
