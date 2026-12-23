import type { AgentKind, TabAgent } from './types'

/** Agents the phone page can start and list: Antigravity is not part of it. */
export const REMOTE_AGENTS: readonly AgentKind[] = ['claude', 'codex']

export const AGENT_NAMES: Record<TabAgent, string> = {
  claude: 'Claude',
  codex: 'Codex',
  agy: 'Antigravity',
  shell: 'Shell'
}

export const AGENT_MARKS: Record<AgentKind, string> = { claude: 'C', codex: 'X', agy: 'A' }
