import { describe, expect, it } from 'vitest'
import { MISSION_WORKERS, modelFits, resolveWorkers, workerPreset } from '../../src/shared/missionWorkers'

describe('mission worker presets', () => {
  it('has an implementer and a reviewer for each provider', () => {
    for (const provider of ['claude', 'codex'] as const) {
      const roles = MISSION_WORKERS.filter(p => p.provider === provider).map(p => p.role).sort()
      expect(roles).toEqual(['implement', 'review'])
    }
    expect(new Set(MISSION_WORKERS.map(p => p.id)).size).toBe(MISSION_WORKERS.length)
  })

  it('only gives each preset a model its provider accepts', () => {
    for (const p of MISSION_WORKERS) expect(modelFits(p.provider, p.model)).toBe(true)
  })

  it('finds a preset by id and provider', () => {
    expect(workerPreset('codex-reviewer', 'codex')?.role).toBe('review')
    expect(workerPreset('codex-reviewer', 'claude')).toBeUndefined()
    expect(workerPreset('nobody')).toBeUndefined()
  })

  it('takes the model from the preset, not the request', () => {
    const [implementer] = resolveWorkers([{ id: 'claude-implementer', provider: 'claude', model: 'haiku' }, { id: 'claude-reviewer', provider: 'claude' }], false)
    expect(implementer.model).toBe('sonnet')
  })

  it('refuses unknown workers and a team with nobody to implement', () => {
    expect(() => resolveWorkers([{ id: 'maya', provider: 'claude' }], false)).toThrow(/list/)
    expect(() => resolveWorkers([{ id: 'claude-reviewer', provider: 'claude' }, { id: 'codex-reviewer', provider: 'codex' }], true)).toThrow(/changes/)
  })

  it('needs the implementer on the primary provider unless switching is allowed', () => {
    const team = [{ id: 'claude-reviewer', provider: 'claude' as const }, { id: 'codex-implementer', provider: 'codex' as const }]
    expect(() => resolveWorkers(team, false)).toThrow(/primary provider/)
    expect(resolveWorkers(team, true)).toHaveLength(2)
  })
})
