import { describe, expect, it } from 'vitest'
import type { ChatItem } from '../../src/shared/chatLog'
import { newRelay, withSwitch } from '../../src/shared/relay'
import { buildJoinText } from '../../src/shared/relayText'
import { itemsAfterTurn, mergeRelayThread, splitAtRelayPrompts } from '../../src/shared/relayThread'

const user = (id: string, text: string): ChatItem => ({ kind: 'message', id, role: 'user', text })
const say = (id: string, text: string): ChatItem => ({ kind: 'message', id, role: 'agent', text })
const prompt = (): ChatItem => user('p', buildJoinText({ agent: 'codex', project: 'p', items: [user('x', 'hi')] }).text)

const first = { kind: 'first' as const, turns: 1, tokens: 500, trimmed: false }
const back = { kind: 'return' as const, turns: 1, tokens: 200, trimmed: false }

describe('mergeRelayThread', () => {
  it('shows a single agent as it is, every item marked', () => {
    const relay = newRelay({ id: 'r', title: '', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 })
    const { items } = mergeRelayThread(relay, { claude: [user('u1', 'hi'), say('a1', 'hello')] })
    expect(items.map((item) => item.id)).toEqual(['u1', 'a1'])
    expect(items[1]).toMatchObject({ agent: 'claude' })
  })

  it('puts a divider at every switch and hides the texts Dawsha handed the agents', () => {
    let relay = newRelay({ id: 'r', title: '', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 })
    relay = withSwitch(relay, 'codex', first, 1, 2)
    const { items } = mergeRelayThread(relay, {
      claude: [user('u1', 'hi'), say('a1', 'hello')],
      codex: [prompt(), say('c0', 'caught up'), user('u2', 'second'), say('c1', 'a different take')]
    })
    expect(items.map((item) => item.id)).toEqual(['u1', 'a1', 'relay-switch-1', 'c0', 'u2', 'c1'])
    const divider = items[2]
    expect(divider.kind === 'notice' && divider.notice === 'switch' && divider.switched?.agent).toBe('codex')
    expect(divider.kind === 'notice' && divider.detail?.startsWith('[Dawsha relay]')).toBe(true)
    expect(items[5]).toMatchObject({ agent: 'codex' })
  })

  it('splits a returning agent session into its stretches', () => {
    let relay = newRelay({ id: 'r', title: '', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 })
    relay = withSwitch(relay, 'codex', first, 1, 2)
    relay = withSwitch(relay, 'claude', back, 2, 3)
    const { items } = mergeRelayThread(relay, {
      claude: [user('u1', 'hi'), say('a1', 'hello'), prompt(), say('a2', 'back'), user('u3', 'third')],
      codex: [prompt(), user('u2', 'second'), say('c1', 'take')]
    })
    expect(items.map((item) => item.id)).toEqual(['u1', 'a1', 'relay-switch-1', 'u2', 'c1', 'relay-switch-2', 'a2', 'u3'])
  })

  it('shows an empty stretch for an agent whose session has no log yet', () => {
    let relay = newRelay({ id: 'r', title: '', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 })
    relay = withSwitch(relay, 'codex', first, 1, 2)
    const { items } = mergeRelayThread(relay, { claude: [user('u1', 'hi')] })
    expect(items.map((item) => item.id)).toEqual(['u1', 'relay-switch-1'])
  })

  it('lines up with the latest stretches when the log is cut at the front', () => {
    let relay = newRelay({ id: 'r', title: '', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 })
    relay = withSwitch(relay, 'codex', first, 1, 2)
    relay = withSwitch(relay, 'claude', back, 2, 3)
    const { items } = mergeRelayThread(relay, { claude: [say('late', 'tail of the first stretch'), prompt(), say('a2', 'back')], codex: [prompt(), user('u2', 'x')] })
    const ids = items.map((item) => item.id)
    expect(ids).toContain('a2')
    expect(ids.indexOf('relay-switch-2')).toBeLessThan(ids.indexOf('a2'))
  })

  it('reports an agent that ended in a usage limit and clears it once it speaks again', () => {
    let relay = newRelay({ id: 'r', title: '', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 })
    const limit: ChatItem = { kind: 'notice', id: 'l', notice: 'limit', text: 'limit', resetsAt: 5000 }
    expect(mergeRelayThread(relay, { claude: [user('u1', 'hi'), limit] }).limited).toEqual({ claude: 5000 })
    relay = withSwitch(relay, 'codex', first, 1, 2)
    expect(mergeRelayThread(relay, { claude: [user('u1', 'hi'), limit], codex: [prompt(), say('c', 'ok')] }).limited).toEqual({ claude: 5000 })
  })
})

describe('helpers', () => {
  it('splits a log at the relay prompts', () => {
    expect(splitAtRelayPrompts([say('a', 'x'), prompt(), say('b', 'y')]).map((part) => part.items.map((item) => item.id))).toEqual([['a'], ['b']])
  })

  it('returns what a thread holds after some turns', () => {
    const items = [user('u1', 'a'), say('a1', 'b'), user('u2', 'c'), say('a2', 'd')]
    expect(itemsAfterTurn(items, 1).map((item) => item.id)).toEqual(['u2', 'a2'])
    expect(itemsAfterTurn(items, 2)).toEqual([])
  })
})
