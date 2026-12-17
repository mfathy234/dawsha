import { describe, expect, it } from 'vitest'
import { activeLeg, hasJoined, joinedAgents, lastSeenTurn, newRelay, relayTitle, sanitizeRelays, sessionOf, withSession, withSwitch } from '../../src/shared/relay'

const base = () => newRelay({ id: 'r1', title: 'fix login', projectId: 'p', agent: 'claude', fullAccess: false, now: 100 })
const join = { kind: 'first' as const, turns: 3, tokens: 900, trimmed: false }

describe('relay record', () => {
  it('starts with one stretch of the first agent', () => {
    const relay = base()
    expect(relay.activeAgent).toBe('claude')
    expect(relay.legs).toHaveLength(1)
    expect(relay.legs[0]).toMatchObject({ agent: 'claude', fromTurn: 0, join: { kind: 'start' } })
  })

  it('a switch closes the active stretch and opens one for the new agent without changing the old record', () => {
    const relay = base()
    const next = withSwitch(relay, 'codex', join, 3, 200)
    expect(relay.legs).toHaveLength(1)
    expect(relay.legs[0].toTurn).toBeUndefined()
    expect(next.activeAgent).toBe('codex')
    expect(next.legs[0].toTurn).toBe(3)
    expect(activeLeg(next)).toMatchObject({ agent: 'codex', fromTurn: 3, at: 200, join })
    expect(joinedAgents(next)).toEqual(['claude', 'codex'])
    expect(hasJoined(next, 'codex')).toBe(true)
  })

  it('a returning agent keeps its own session and knows where it stopped', () => {
    let relay = withSession(base(), 'claude', 'sess-c')
    relay = withSwitch(relay, 'codex', join, 3, 200)
    relay = withSwitch(relay, 'claude', { kind: 'return', turns: 2, tokens: 100, trimmed: false }, 5, 300)
    expect(activeLeg(relay).sessionId).toBe('sess-c')
    expect(lastSeenTurn(relay, 'codex')).toBe(5)
    expect(lastSeenTurn(relay, 'claude')).toBe(5)
    relay = withSwitch(relay, 'codex', { ...join, kind: 'return' }, 7, 400)
    expect(lastSeenTurn(relay, 'claude')).toBe(7)
    expect(lastSeenTurn(relay, 'codex')).toBe(7)
  })

  it('withSession returns the same object when the session is already known', () => {
    const relay = withSession(base(), 'claude', 'a')
    expect(withSession(relay, 'claude', 'a')).toBe(relay)
    expect(sessionOf(relay, 'claude')).toBe('a')
    expect(sessionOf(relay, 'codex')).toBeUndefined()
  })

  it('titles are one short line', () => {
    expect(relayTitle('  fix\n the   login  ')).toBe('fix the login')
    expect(relayTitle('x'.repeat(100))).toHaveLength(60)
  })
})

describe('sanitizeRelays', () => {
  it('keeps a good record and drops junk, duplicates and unknown projects', () => {
    const good = withSwitch(base(), 'codex', join, 3, 200)
    const out = sanitizeRelays([good, good, null, 5, { id: 'x' }, { ...good, id: 'r2', projectId: 'gone' }], new Set(['p']))
    expect(out).toEqual([good])
  })

  it('repairs an active agent that never joined and a bad session id', () => {
    const [record] = sanitizeRelays([{ ...base(), activeAgent: 'codex', legs: [{ agent: 'claude', sessionId: '../bad id', at: 1, fromTurn: 0, join: {} }] }])
    expect(record.activeAgent).toBe('claude')
    expect(record.legs[0].sessionId).toBeUndefined()
    expect(record.legs[0].join).toEqual({ kind: 'start', turns: 0, tokens: 0, trimmed: false })
  })

  it('is empty for anything that is not a list', () => {
    expect(sanitizeRelays(undefined)).toEqual([])
    expect(sanitizeRelays({})).toEqual([])
  })
})
