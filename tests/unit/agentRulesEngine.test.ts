import { afterEach, describe, expect, it, vi } from 'vitest'
import { explainDetection } from '../../src/shared/agentRules/engine'
import type { AgentRule } from '../../src/shared/agentRules/types'

afterEach(() => vi.restoreAllMocks())

const CODEX_BLOCKED = '› fix the tests\nAllow command?\npress enter to confirm or esc to cancel'

describe('detection memo', () => {
  it('returns the same detection for an identical screen', () => {
    const first = explainDetection('codex', CODEX_BLOCKED)
    expect(first?.state).toBe('blocked')
    expect(explainDetection('codex', CODEX_BLOCKED)).toBe(first)
  })
  it('does not reuse a detection across agents, titles or options', () => {
    expect(explainDetection('codex', { text: '', title: '⠋ Working' })?.state).toBe('working')
    expect(explainDetection('codex', { text: '', title: '⠋ Working' }, { titleSpinner: false })).toBeNull()
    expect(explainDetection('codex', { text: '', title: 'idle' })).toBeNull()
  })
  it('keeps answering correctly after more than 64 distinct screens', () => {
    for (let i = 0; i < 100; i += 1) explainDetection('codex', `screen ${i}`)
    expect(explainDetection('codex', CODEX_BLOCKED)?.ruleId).toBe('codex.live_blocker')
  })
})

describe('bounded input', () => {
  it('still finds a prompt below a huge wrapped line', () => {
    const screen = `${'x'.repeat(100_000)}\n${CODEX_BLOCKED}`
    expect(explainDetection('codex', screen)?.ruleId).toBe('codex.live_blocker')
  })
})

describe('rule time budget', () => {
  it('disables a rule that takes over 100 ms and falls back to no match', () => {
    const slow: AgentRule = { agent: 'codex', id: 'budget_probe', state: 'blocked', priority: 2000, region: 'recent', matchers: [{ regex: '^(a+)+$', flags: 'm' }] }
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined)
    const screen = `${'a'.repeat(23)}b`
    expect(explainDetection('codex', screen, { enhanced: true, overrides: [slow] })).toBeNull()
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('codex.budget_probe'))
    const started = performance.now()
    expect(explainDetection('codex', `${screen}\n`, { enhanced: true, overrides: [slow] })).toBeNull()
    expect(performance.now() - started).toBeLessThan(50)
    expect(warn).toHaveBeenCalledTimes(1)
  })
})
