import { describe, expect, it } from 'vitest'
import { ActivityTracker, LIVE_MS } from '../../src/shared/inventoryActivity'

describe('ActivityTracker', () => {
  it('animates nothing on the first draw', () => {
    const tracker = new ActivityTracker()
    const first = tracker.observe([{ key: 'f:a.ts', sig: '1' }], 0)
    expect([...first.enter, ...first.pulse, ...first.live.keys()]).toEqual([])
  })

  it('slides in a new row and glows a row whose numbers changed, both live for a while', () => {
    const tracker = new ActivityTracker()
    tracker.observe([{ key: 'f:a.ts', sig: '1' }, { key: 'c:github', sig: '1' }], 0)
    const next = tracker.observe([{ key: 'f:a.ts', sig: '2' }, { key: 'c:github', sig: '1' }, { key: 'f:b.ts', sig: '1' }], 1000)
    expect([...next.enter]).toEqual(['f:b.ts'])
    expect([...next.pulse]).toEqual(['f:a.ts'])
    expect(Object.fromEntries(next.live)).toEqual({ 'f:a.ts': LIVE_MS, 'f:b.ts': LIVE_MS })
  })

  it('counts the live time down and then drops the row', () => {
    const tracker = new ActivityTracker()
    tracker.observe([], 0)
    tracker.observe([{ key: 'f:a.ts', sig: '1' }], 1000)
    expect(tracker.observe([{ key: 'f:a.ts', sig: '1' }], 3000).live.get('f:a.ts')).toBe(LIVE_MS - 2000)
    expect(tracker.observe([{ key: 'f:a.ts', sig: '1' }], 1000 + LIVE_MS).live.size).toBe(0)
  })

  it('remembers rows a filter hid, so showing them again is not new', () => {
    const tracker = new ActivityTracker()
    tracker.observe([{ key: 'f:a.ts', sig: '1' }, { key: 'f:b.ts', sig: '1' }], 0)
    tracker.observe([{ key: 'f:a.ts', sig: '1' }], 100)
    const back = tracker.observe([{ key: 'f:a.ts', sig: '1' }, { key: 'f:b.ts', sig: '1' }], 200)
    expect(back.enter.size + back.pulse.size).toBe(0)
  })

  it('starts over for another session', () => {
    const tracker = new ActivityTracker()
    tracker.observe([{ key: 'f:a.ts', sig: '1' }], 0)
    tracker.reset()
    const first = tracker.observe([{ key: 'f:z.ts', sig: '1' }], 10)
    expect(first.enter.size).toBe(0)
  })
})
