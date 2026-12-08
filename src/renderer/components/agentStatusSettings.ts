import { AGENT_STATUS_SETTINGS, type AgentStatusKey } from '../../shared/settingsSchema'
import type { Settings } from '../../shared/types'
import { saveSettings } from '../actions'
import { h } from '../dom'
import { store } from '../state'

export function setAgentStatus(key: AgentStatusKey, enabled: boolean): void {
  const agentStatus = { ...store.state.settings.agentStatus, [key]: enabled }
  store.patch({ settings: { ...store.state.settings, agentStatus } })
  void saveSettings({ agentStatus })
}

export function agentStatusSettings(settings: Settings): HTMLElement[] {
  return AGENT_STATUS_SETTINGS.map(({ key, label, description }) => h('div', { class: 'set-row' },
    h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, label), h('p', { class: 'hint' }, description)),
    h('div', { class: 'set-control' }, h('button', {
      class: 'toggle', type: 'button', id: `agent-status-${key}`, role: 'switch', 'aria-label': label,
      'aria-checked': String(settings.agentStatus[key]),
      onClick: () => setAgentStatus(key, !store.state.settings.agentStatus[key])
    }))
  ))
}
