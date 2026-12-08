import { afterEach, describe, expect, it, vi } from 'vitest'
import { promptRefusal, PromptStartWatch } from '../../src/shared/promptGuard'

afterEach(() => vi.useRealTimers())

describe('programmatic prompt guard', () => {
  const session = { label: 'Maya', agent: 'claude' as const, tail: '', state: 'idle' as const }

  it.each(['needs', 'blocked'] as const)('refuses a %s session with its name', (state) => {
    expect(promptRefusal({ ...session, state })).toBe('Maya is waiting for your approval; answer it first')
  })

  it('checks the current permission screen even before observed state catches up', () => {
    expect(promptRefusal({ ...session, tail: 'Do you want to proceed?\n1. Yes\n3. No' })).toContain('answer it first')
  })

  it('respects the guard toggle and permits normal prompts', () => {
    expect(promptRefusal({ ...session, state: 'blocked', enabled: false })).toBeNull()
    expect(promptRefusal(session)).toBeNull()
  })
})

describe('submitted prompt start notice', () => {
  it('warns quietly once after five seconds with no working or blocked state', () => {
    vi.useFakeTimers()
    const notice = vi.fn()
    const watch = new PromptStartWatch(notice)
    watch.submitted('t', 'Maya')
    vi.advanceTimersByTime(4999)
    expect(notice).not.toHaveBeenCalled()
    vi.advanceTimersByTime(1)
    expect(notice).toHaveBeenCalledExactlyOnceWith('Maya did not start; check the pane')
    vi.advanceTimersByTime(5000)
    expect(notice).toHaveBeenCalledTimes(1)
  })

  it.each(['working', 'busy', 'needs', 'blocked'] as const)('accepts even a transient %s state', (state) => {
    vi.useFakeTimers()
    const notice = vi.fn()
    const watch = new PromptStartWatch(notice)
    watch.submitted('t', 'Maya')
    watch.observe('t', state)
    watch.observe('t', 'idle')
    vi.advanceTimersByTime(5000)
    expect(notice).not.toHaveBeenCalled()
  })

  it('never starts a watch for draft text and respects the notice toggle at delivery', () => {
    vi.useFakeTimers()
    const notice = vi.fn()
    let enabled = true
    const watch = new PromptStartWatch(notice, () => enabled)
    vi.advanceTimersByTime(5000)
    expect(notice).not.toHaveBeenCalled()
    watch.submitted('t', 'Maya')
    enabled = false
    vi.advanceTimersByTime(5000)
    expect(notice).not.toHaveBeenCalled()
  })

  it('replaces older watches and cancels sessions that close', () => {
    vi.useFakeTimers()
    const notice = vi.fn()
    const watch = new PromptStartWatch(notice)
    watch.submitted('t', 'Old')
    vi.advanceTimersByTime(2000)
    watch.submitted('t', 'New')
    vi.advanceTimersByTime(3000)
    expect(notice).not.toHaveBeenCalled()
    watch.observe('t', 'exited')
    vi.advanceTimersByTime(2000)
    expect(notice).not.toHaveBeenCalled()
  })
})
