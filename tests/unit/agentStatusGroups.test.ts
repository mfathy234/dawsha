import { describe, expect, it } from 'vitest'
import { AGENT_STATUS_GROUPS, groupSummary, requiresConfirmation } from '../../src/shared/agentStatusGroups'
import { AGENT_CONTROL_OPTION_KEYS, AGENT_STATUS_SETTINGS, defaultAgentStatus } from '../../src/shared/settingsSchema'

describe('agent status groups', () => {
  it('puts every setting except agent control in exactly one goal card', () => {
    const grouped = AGENT_STATUS_GROUPS.flatMap(group => group.keys)
    const expected = AGENT_STATUS_SETTINGS.map(setting => setting.key).filter(key => key !== 'agentControl' && !AGENT_CONTROL_OPTION_KEYS.includes(key))
    expect([...grouped].sort()).toEqual([...expected].sort())
  })

  it('summarises how many switches in a card are on', () => {
    const settings = { ...defaultAgentStatus(), explainState: false }
    expect(groupSummary(AGENT_STATUS_GROUPS[0], settings)).toBe('2 of 3 on')
    expect(groupSummary(AGENT_STATUS_GROUPS[1], defaultAgentStatus())).toBe('2 of 2 on')
  })

  it('asks for confirmation only when turning agent control on', () => {
    expect(requiresConfirmation('agentControl', true)).toBe(true)
    expect(requiresConfirmation('agentControl', false)).toBe(false)
    expect(requiresConfirmation('peekAgents', true)).toBe(false)
  })
})
