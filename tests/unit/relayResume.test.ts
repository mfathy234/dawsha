import { describe, expect, it } from 'vitest'
import { newRelay, withSession, withSwitch } from '../../src/shared/relay'
import { collapseRelaySessions } from '../../src/shared/relayResume'
import type { ResumeSession } from '../../src/shared/types'

const session = (agent: 'claude' | 'codex', id: string, modifiedAt: number, messageCount = 2): ResumeSession => ({ agent, id, title: id, projectId: 'p', modifiedAt, startedAt: modifiedAt - 10, messageCount })

describe('collapseRelaySessions', () => {
  it('leaves a list without relays as it is', () => {
    const list = [session('claude', 'a', 5)]
    expect(collapseRelaySessions(list, [])).toEqual(list)
  })

  it('shows one entry per relay, named after it and as recent as its newest session', () => {
    let relay = newRelay({ id: 'r', title: 'Build the parser', projectId: 'p', agent: 'claude', fullAccess: false, now: 1 })
    relay = withSession(relay, 'claude', 'c1')
    relay = withSwitch(relay, 'codex', { kind: 'first', turns: 1, tokens: 10, trimmed: false }, 1, 2)
    relay = withSession(relay, 'codex', 'x1')
    const out = collapseRelaySessions([session('claude', 'c1', 100, 4), session('claude', 'other', 90), session('codex', 'x1', 120, 6)], [relay])
    expect(out.map((item) => item.id)).toEqual(['x1', 'other'])
    expect(out[0]).toMatchObject({ relayId: 'r', title: 'Build the parser', modifiedAt: 120, messageCount: 10, startedAt: 90 })
    expect(out[1].relayId).toBeUndefined()
  })
})
