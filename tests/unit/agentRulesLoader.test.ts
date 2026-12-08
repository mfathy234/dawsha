import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it, vi } from 'vitest'
import { loadAgentRules } from '../../src/main/agentRules'

describe('local agent rules', () => {
  it('loads validated rules from the user-data folder', () => {
    const folder = mkdtempSync(join(tmpdir(), 'dawsha-rules-'))
    const rules = [{ agent: 'claude', id: 'custom', state: 'blocked', priority: 2000, region: 'recent', matchers: [{ contains: 'Please approve' }] }]
    writeFileSync(join(folder, 'agent-rules.json'), JSON.stringify({ rules }))
    expect(loadAgentRules(folder)).toEqual(rules)
  })
  it('ignores a missing file and warns clearly for a bad file', () => {
    const folder = mkdtempSync(join(tmpdir(), 'dawsha-rules-'))
    const warn = vi.fn()
    expect(loadAgentRules(folder, warn)).toEqual([])
    expect(warn).not.toHaveBeenCalled()
    writeFileSync(join(folder, 'agent-rules.json'), '{ broken')
    expect(loadAgentRules(folder, warn)).toEqual([])
    expect(warn.mock.calls[0][0]).toContain('agent-rules.json')
    expect(warn.mock.calls[0][0]).toContain('ignored')
  })
})
