import type { AgentStatusKey, AgentStatusSettings } from './settingsSchema'

export interface AgentStatusGroup {
  id: 'doing' | 'prompts' | 'layout'
  title: string
  keys: readonly AgentStatusKey[]
}

/** Settings > Agent status groups its switches by what the owner wants, not by where the code lives. */
export const AGENT_STATUS_GROUPS: readonly AgentStatusGroup[] = [
  { id: 'doing', title: 'What agents are doing', keys: ['titleSpinner', 'enhancedDetection', 'explainState'] },
  { id: 'prompts', title: 'Your prompts', keys: ['guardApproval', 'promptStartNotice'] },
  { id: 'layout', title: 'Your layout', keys: ['keepMissingFolders', 'layoutSnapshots', 'peekAgents'] }
]

export const groupSummary = (group: AgentStatusGroup, settings: AgentStatusSettings): string =>
  `${group.keys.filter(key => settings[key]).length} of ${group.keys.length} on`

/** Only the switch that gives agents power over Dawsha needs a deliberate yes. */
export const requiresConfirmation = (key: AgentStatusKey, enabled: boolean): boolean => key === 'agentControl' && enabled

export const AGENT_CONTROL_POWERS = ['open and close panes', 'send prompts to other agents', 'wait for another agent to finish', 'read the screen of agent sessions (other projects ask you first)'] as const
