import { requiresConfirmation } from '../shared/agentStatusGroups'
import type { AgentStatusKey } from '../shared/settingsSchema'
import { saveSettings } from './actions'
import { confirmAgentControl } from './components/agentControlDialog'
import { store } from './state'

export function setAgentStatus(key: AgentStatusKey, enabled: boolean): void {
  const agentStatus = { ...store.state.settings.agentStatus, [key]: enabled }
  store.patch({ settings: { ...store.state.settings, agentStatus } })
  void saveSettings({ agentStatus })
}

/** Turning agent control on is the one switch that asks first; every other switch just flips. */
export async function requestAgentStatus(key: AgentStatusKey, enabled: boolean): Promise<void> {
  if (requiresConfirmation(key, enabled) && !(await confirmAgentControl())) return
  setAgentStatus(key, enabled)
}
