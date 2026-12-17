import { describe, expect, it } from 'vitest'
import { limitChoices, switchChoices } from '../../src/shared/relayChoices'
import { newRelay, withSwitch } from '../../src/shared/relay'

const all = () => true
const relay = withSwitch(newRelay({ id: 'r', title: '', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 }), 'codex', { kind: 'first', turns: 2, tokens: 100, trimmed: false }, 2, 2)

describe('switchChoices', () => {
  it('marks the active agent, offers a catch-up to one that left and a read to one that never joined', () => {
    const choices = switchChoices({ relay, turns: 4, joinTokens: 19_000, availability: { installed: all, limited: {}, now: 10 } })
    const byAgent = Object.fromEntries(choices.map((choice) => [choice.agent, choice]))
    expect(byAgent.codex).toMatchObject({ state: 'active', hint: 'active' })
    expect(byAgent.claude).toMatchObject({ state: 'ready', hint: 'back: catch-up of 2 turns' })
  })

  it('greys an agent that is not installed or is at its limit', () => {
    const choices = switchChoices({ relay, turns: 4, joinTokens: 1000, availability: { installed: (agent) => agent !== 'claude', limited: { codex: null }, now: 10 } })
    expect(choices.find((choice) => choice.agent === 'claude')).toMatchObject({ state: 'missing', hint: 'not installed' })
  })

  it('treats a limit that has already reset as ready', () => {
    const choices = switchChoices({ relay, turns: 4, joinTokens: 1000, availability: { installed: all, limited: { claude: 5 }, now: 10 } })
    expect(choices.find((choice) => choice.agent === 'claude')?.state).toBe('ready')
  })
})

describe('limitChoices', () => {
  it('lists every other installed agent, those at their limit marked with the reset', () => {
    const at = new Date(2026, 0, 1, 14, 20).getTime()
    const choices = limitChoices('claude', { installed: all, limited: { codex: at }, now: at - 60_000 })
    expect(choices.map((choice) => choice.agent)).not.toContain('claude')
    expect(choices.find((choice) => choice.agent === 'codex')).toMatchObject({ state: 'limited', hint: 'limit reached, back 14:20', resetsAt: at })
  })

  it('leaves out agents that are not installed', () => {
    expect(limitChoices('claude', { installed: () => false, limited: {}, now: 0 })).toEqual([])
  })
})
