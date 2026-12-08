import { describe, expect, it } from 'vitest'
import { MAX_AGENT_PANES, openLimit, RateLimiter } from '../../src/shared/agentControlRate'

describe('agent control rate limit', () => {
  it('allows 5 starts a minute per pane and then says when to retry', () => {
    const limiter = new RateLimiter()
    for (let i = 0; i < 5; i += 1) expect(limiter.take('pane-a', 'start', i * 1000)).toEqual({ ok: true })
    expect(limiter.take('pane-a', 'start', 6000)).toEqual({ ok: false, retryAfterMs: 54_000 })
    expect(limiter.take('pane-b', 'start', 6000)).toEqual({ ok: true })
  })

  it('slides: the window frees up one start at a time', () => {
    const limiter = new RateLimiter()
    for (let i = 0; i < 5; i += 1) limiter.take('p', 'start', i * 1000)
    expect(limiter.take('p', 'start', 60_000).ok).toBe(true)
    expect(limiter.take('p', 'start', 60_500).ok).toBe(false)
    expect(limiter.take('p', 'start', 61_000).ok).toBe(true)
  })

  it('allows 30 prompts a minute and keeps the kinds apart', () => {
    const limiter = new RateLimiter()
    for (let i = 0; i < 30; i += 1) expect(limiter.take('p', 'prompt', i).ok).toBe(true)
    expect(limiter.take('p', 'prompt', 31).ok).toBe(false)
    expect(limiter.take('p', 'start', 31).ok).toBe(true)
    expect(limiter.take('p', 'other', 31).ok).toBe(true)
  })

  it('does not count refused calls, so waiting out the window always works', () => {
    const limiter = new RateLimiter({ start: { max: 1, windowMs: 1000 }, prompt: { max: 1, windowMs: 1000 }, other: { max: 1, windowMs: 1000 } })
    limiter.take('p', 'start', 0)
    for (let at = 100; at < 900; at += 100) expect(limiter.take('p', 'start', at).ok).toBe(false)
    expect(limiter.take('p', 'start', 1000).ok).toBe(true)
  })

  it('forgets a pane', () => {
    const limiter = new RateLimiter()
    for (let i = 0; i < 5; i += 1) limiter.take('p', 'start', i)
    limiter.forget('p')
    expect(limiter.take('p', 'start', 10).ok).toBe(true)
  })
})

describe('agent pane limits', () => {
  const human = (id: string) => ({ id, openedByPaneId: null })
  const byAgent = (id: string, by: string) => ({ id, openedByPaneId: by })

  it('allows opening beside a person-opened pane', () => {
    expect(openLimit([human('a')], 'a')).toBeNull()
  })

  it('refuses a ninth live pane opened by agents', () => {
    const panes = [human('a'), ...Array.from({ length: MAX_AGENT_PANES }, (_, i) => byAgent(`n${i}`, 'a'))]
    expect(openLimit(panes.slice(0, MAX_AGENT_PANES), 'a')).toBeNull()
    expect(openLimit(panes, 'a')).toMatchObject({ code: 'agent_limit' })
  })

  it('refuses a chain deeper than 2', () => {
    const panes = [human('a'), byAgent('b', 'a'), byAgent('c', 'b')]
    expect(openLimit(panes.slice(0, 2), 'b')).toBeNull()
    expect(openLimit(panes, 'c')).toMatchObject({ code: 'agent_depth' })
  })

  it('does not loop on a broken chain', () => {
    expect(openLimit([byAgent('a', 'b'), byAgent('b', 'a')], 'a')).toMatchObject({ code: 'agent_depth' })
  })
})

describe('forget', () => {
  it('drops a closed pane so a new one starts fresh', () => {
    const limiter = new RateLimiter()
    for (let i = 0; i < 5; i += 1) limiter.take('p', 'start', i)
    limiter.forget('p')
    expect(limiter.take('p', 'start', 10).ok).toBe(true)
  })
})
