import './agentStatus.css'
import { AGENT_STATUS_GROUPS, groupSummary } from '../../shared/agentStatusGroups'
import { AGENT_STATUS_SETTINGS, type AgentStatusKey } from '../../shared/settingsSchema'
import type { Settings } from '../../shared/types'
import { requestAgentStatus, setAgentStatus } from '../agentStatusActions'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { restoreEarlierLayout } from '../layoutSnapshotActions'
import { store } from '../state'
import { AgentRulesCard } from './agentRulesCard'

const rulesCard = new AgentRulesCard()
const textOf = (key: AgentStatusKey) => AGENT_STATUS_SETTINGS.find(setting => setting.key === key)!

function switchFor(key: AgentStatusKey, settings: Settings): HTMLElement {
  const { label } = textOf(key)
  return h('button', {
    class: 'toggle', type: 'button', id: `agent-status-${key}`, role: 'switch', 'aria-label': label,
    'aria-checked': String(settings.agentStatus[key]),
    onClick: () => void requestAgentStatus(key, !store.state.settings.agentStatus[key])
  })
}

function settingRow(key: AgentStatusKey, settings: Settings, extra?: HTMLElement): HTMLElement {
  const { label, description } = textOf(key)
  return h('div', { class: 'set-row agent-status-row' },
    h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, label), h('p', { class: 'hint' }, description), extra ?? null),
    h('div', { class: 'set-control' }, switchFor(key, settings)))
}

const restoreButton = (): HTMLElement => h('button', { class: 'btn small', type: 'button', id: 'agent-status-restore', onClick: () => void restoreEarlierLayout() }, icon(ICONS.history), 'Restore an earlier layout…')

function goalCard(group: typeof AGENT_STATUS_GROUPS[number], settings: Settings): HTMLElement {
  return h('section', { class: 'agcard', 'aria-label': group.title },
    h('h4', {}, group.title, h('span', { class: 'cnt-note' }, groupSummary(group, settings.agentStatus))),
    ...group.keys.map(key => settingRow(key, settings, key === 'layoutSnapshots' ? restoreButton() : undefined)))
}

const comingNext = (): HTMLElement => h('span', { class: 'coming-next' }, 'Coming next')

function controlOptions(): HTMLElement {
  const disabledSwitch = (label: string): HTMLElement => h('button', { class: 'toggle', type: 'button', role: 'switch', 'aria-label': label, 'aria-checked': 'true', disabled: true })
  const option = (name: string, hint: string): HTMLElement => h('div', { class: 'set-row agent-status-row' },
    h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, name, comingNext()), h('p', { class: 'hint' }, hint)),
    h('div', { class: 'set-control' }, disabledSwitch(name)))
  return h('div', { class: 'agent-control-options', 'aria-label': 'Agent control options, available soon' },
    option('Ask me before an agent opens a pane', 'Shows the agent, folder and command first.'),
    option('Ask me before an agent types into another agent', 'Shows both sessions and the exact text. Allow once, Always or Deny.'),
    h('div', { class: 'rulebox' }, h('div', { class: 'line' },
      h('span', { class: 'set-name grow' }, 'The Dawsha skill teaches an agent the commands.', comingNext()),
      h('button', { class: 'btn small', type: 'button', disabled: true }, 'Install for Claude, Codex'))))
}

function controlCard(settings: Settings): HTMLElement {
  const on = settings.agentStatus.agentControl
  const { description } = textOf('agentControl')
  const action = on
    ? h('button', { class: 'btn small danger-text', type: 'button', id: 'agent-status-agentControl', onClick: () => setAgentStatus('agentControl', false) }, 'Turn off agent control')
    : h('button', { class: 'btn', type: 'button', id: 'agent-status-agentControl', onClick: () => void requestAgentStatus('agentControl', true) }, 'Turn on…')
  return h('section', { class: `agcard agcard-control${on ? ' on' : ''}`, 'aria-label': 'Agents controlling Dawsha' },
    h('h4', {}, 'Agents controlling Dawsha', h('span', { class: `agent-badge${on ? ' warn' : ''}` }, on ? 'On' : 'Off')),
    h('p', { class: 'hint agent-control-lede' }, description),
    on ? controlOptions() : null, action)
}

export function agentStatusSettings(settings: Settings): HTMLElement[] {
  const rules = h('section', { class: 'agcard', 'aria-label': 'Detection rules' },
    h('h4', {}, 'Detection rules'),
    h('p', { class: 'hint' }, 'Add or correct how Dawsha recognises a state. Your rules are checked before the built-in ones.'),
    rulesCard.el)
  void rulesCard.refresh()
  return [
    h('div', { class: 'agent-status-grid' },
      goalCard(AGENT_STATUS_GROUPS[0], settings),
      h('div', { class: 'agent-status-col' }, goalCard(AGENT_STATUS_GROUPS[1], settings), goalCard(AGENT_STATUS_GROUPS[2], settings))),
    rules, controlCard(settings)
  ]
}
