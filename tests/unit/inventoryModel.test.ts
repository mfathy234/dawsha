import { describe, expect, it, vi } from 'vitest'
import type { PullEntry } from '../../src/shared/chatInventory'
import { agoShort, pullsCount, RECONNECT_COMMAND, sendReconnect, splitPulls } from '../../src/renderer/inventory/inventoryModel'

const pull = (number: number, state: PullEntry['state']): PullEntry => ({
  key: `https://github.com/o/r/pull/${number}`,
  url: `https://github.com/o/r/pull/${number}`,
  host: 'github',
  repo: 'o/r',
  number,
  title: `PR ${number}`,
  state,
  lastAt: 0
})

describe('Pull requests: Earlier folding', () => {
  const pulls = [pull(1, 'opened'), pull(2, 'merged'), pull(3, 'opened'), pull(4, 'closed'), pull(5, 'seen')]

  it('keeps open ones in the list and folds merged, closed and seen ones under Earlier, in order', () => {
    const { live, earlier } = splitPulls(pulls)
    expect(live.map((entry) => entry.number)).toEqual([1, 3])
    expect(earlier.map((entry) => entry.number)).toEqual([2, 4, 5])
  })

  it('has nothing to fold when every pull request is open, and nothing open when all are finished', () => {
    expect(splitPulls([pull(1, 'opened')]).earlier).toEqual([])
    expect(splitPulls([pull(1, 'merged'), pull(2, 'seen')]).live).toEqual([])
  })

  it('counts the open ones in the header, or all of them when none is open', () => {
    expect(pullsCount(pulls)).toBe('2 open')
    expect(pullsCount([pull(1, 'merged'), pull(2, 'seen')])).toBe('2')
    expect(pullsCount([])).toBe('')
  })
})

describe('agoShort', () => {
  const now = Date.UTC(2026, 11, 8, 12, 0, 0)

  it('reads in minutes, hours and days, and calls one day yesterday', () => {
    expect(agoShort(now - 20_000, now)).toBe('just now')
    expect(agoShort(now - 12 * 60_000, now)).toBe('12 min ago')
    expect(agoShort(now - 2 * 3_600_000, now)).toBe('2 h ago')
    expect(agoShort(now - 26 * 3_600_000, now)).toBe('yesterday')
    expect(agoShort(now - 3 * 86_400_000, now)).toBe('3 d ago')
  })

  it('says nothing when the time is unknown', () => {
    expect(agoShort(0, now)).toBe('')
  })
})

describe('Reconnect', () => {
  it('types /mcp into the session through the send path', () => {
    const send = vi.fn(() => null)
    const tell = vi.fn()
    expect(sendReconnect('pane-1', send, tell)).toBe(true)
    expect(send).toHaveBeenCalledWith('pane-1', '/mcp')
    expect(RECONNECT_COMMAND).toBe('/mcp')
    expect(tell).not.toHaveBeenCalled()
  })

  it('shows the refusal and reports that nothing was sent', () => {
    const tell = vi.fn()
    expect(sendReconnect('pane-1', () => 'That session is waiting for an answer.', tell)).toBe(false)
    expect(tell).toHaveBeenCalledWith('That session is waiting for an answer.')
  })
})
