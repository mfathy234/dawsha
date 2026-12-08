import { describe, expect, it } from 'vitest'
import { PaneRegistry, sameSecret } from '../../src/main/paneRegistry'

const identity = { paneId: 'pane-1', ptyId: 'tab-1', agent: 'claude' as const, cwd: '/work' }

describe('pane registry', () => {
  it('gives each terminal its Dawsha variables', () => {
    const registry = new PaneRegistry('/app/dawsha')
    const env = registry.environment(identity)
    expect(env.DAWSHA_ENV).toBe('1')
    expect(env.DAWSHA_PANE_ID).toBe('pane-1')
    expect(env.DAWSHA_PANE_TOKEN).toMatch(/^[0-9a-f]{64}$/)
    expect(env.DAWSHA_CLI).toBe('/app/dawsha')
    expect(new PaneRegistry(null).environment(identity).DAWSHA_CLI).toBeUndefined()
  })

  it('gives every terminal its own secret and keeps it across a restart of the same terminal', () => {
    const registry = new PaneRegistry()
    const first = registry.environment(identity).DAWSHA_PANE_TOKEN
    const other = registry.environment({ ...identity, paneId: 'pane-2', ptyId: 'tab-2' }).DAWSHA_PANE_TOKEN
    expect(first).not.toBe(other)
    expect(registry.environment(identity).DAWSHA_PANE_TOKEN).toBe(first)
  })

  it('accepts only the right id with the right secret', () => {
    const registry = new PaneRegistry()
    const token = registry.environment(identity).DAWSHA_PANE_TOKEN
    const other = registry.environment({ ...identity, paneId: 'pane-2', ptyId: 'tab-2' }).DAWSHA_PANE_TOKEN
    expect(registry.authenticate('pane-1', token)).toEqual(identity)
    expect(registry.authenticate('pane-1', other)).toBeNull()
    expect(registry.authenticate('pane-1', token.slice(0, -1))).toBeNull()
    expect(registry.authenticate('pane-1', `${token}0`)).toBeNull()
    expect(registry.authenticate('nope', token)).toBeNull()
    expect(registry.authenticate('pane-1', '')).toBeNull()
    expect(registry.authenticate('', token)).toBeNull()
    expect(registry.authenticate(undefined, undefined)).toBeNull()
    expect(registry.authenticate(7, 8)).toBeNull()
  })

  it('stops accepting a terminal once it is released', () => {
    const registry = new PaneRegistry()
    const token = registry.environment(identity).DAWSHA_PANE_TOKEN
    registry.release('tab-1')
    expect(registry.authenticate('pane-1', token)).toBeNull()
  })

  it('never returns the secret in the identity it hands back', () => {
    const registry = new PaneRegistry()
    const token = registry.environment(identity).DAWSHA_PANE_TOKEN
    expect(JSON.stringify(registry.authenticate('pane-1', token))).not.toContain(token)
  })

  it('compares secrets of any length without throwing', () => {
    expect(sameSecret('abc', 'abc')).toBe(true)
    expect(sameSecret('abc', 'abd')).toBe(false)
    expect(sameSecret('abc', 'abcdef')).toBe(false)
    expect(sameSecret('', '')).toBe(true)
  })
})

describe('release listeners', () => {
  it('tell when the last terminal of a pane is gone', () => {
    const registry = new PaneRegistry()
    const gone: string[] = []
    registry.onRelease((identity) => gone.push(identity.paneId))
    registry.register({ paneId: 'p', ptyId: 'p1', agent: 'claude', cwd: '/w' })
    registry.register({ paneId: 'p', ptyId: 'p2', agent: 'shell', cwd: '/w' })
    registry.release('p1')
    expect(gone).toEqual([])
    registry.release('p2')
    registry.release('p2')
    expect(gone).toEqual(['p'])
  })
})
