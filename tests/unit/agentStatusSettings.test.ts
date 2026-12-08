import { describe, expect, it } from 'vitest'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'
import { buildEnvelope, parseTransfer, planImport } from '../../src/shared/settingsTransfer'
import { sectionsMatching } from '../../src/shared/settingsSearch'

const keys = ['titleSpinner', 'enhancedDetection', 'guardApproval', 'promptStartNotice', 'keepMissingFolders', 'layoutSnapshots'] as const

describe('Agent status settings', () => {
  it('defaults every feature on and migrates only explicit false as off', () => {
    for (const key of keys) {
      expect(defaultSettings().agentStatus?.[key]).toBe(true)
      expect(migrateSettings({ agentStatus: { [key]: false } }).agentStatus?.[key]).toBe(false)
      expect(migrateSettings({ agentStatus: { [key]: 'no' } }).agentStatus?.[key]).toBe(true)
    }
  })

  it('exports and imports all preferences and rejects malformed toggles', () => {
    const current = defaultSettings()
    const agentStatus = Object.fromEntries(keys.map(key => [key, false]))
    const envelope = buildEnvelope({ ...current, agentStatus } as typeof current, '1.12.2', new Date())
    expect(envelope.data.agentStatus).toEqual(agentStatus)
    const parsed = parseTransfer(JSON.stringify(envelope))
    expect(parsed.ok).toBe(true)
    if (!parsed.ok) throw new Error(parsed.error)
    for (const mode of ['merge', 'replace'] as const) {
      const plan = planImport({ current, data: parsed.transfer.data, mode, missingFolders: new Set(), newId: () => 'new' })
      expect(plan.patch.agentStatus).toEqual(agentStatus)
      expect(plan.summary.preferences).toContain('Agent status')
    }
    expect(parseTransfer(JSON.stringify({ ...envelope, data: { agentStatus: { titleSpinner: 'yes' } } })).ok).toBe(false)
  })

  it('finds approval, spinner and layout preferences in Agent status', () => {
    const sections = [{ id: 'agent-status', label: 'Agent status', lede: '' }]
    for (const query of ['title spinner', 'MCP', 'waiting approval', 'layout snapshots', 'folder gone']) {
      expect(sectionsMatching(sections, query)).toEqual(sections)
    }
  })
})
