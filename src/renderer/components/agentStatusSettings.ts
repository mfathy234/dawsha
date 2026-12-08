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
import { AgentSkillBlock } from './agentSkillBlock'
import { agentMark } from './agentMark'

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

const skillBlock = new AgentSkillBlock()

const AGENT_CHOICES: readonly { key: AgentStatusKey; label: string; kind: 'claude' | 'codex' | 'gemini' }[] = [
  { key: 'agentControlClaude', label: 'Claude', kind: 'claude' },
  { key: 'agentControlCodex', label: 'Codex', kind: 'codex' },
  { key: 'agentControlGemini', label: 'Gemini', kind: 'gemini' }
]

function agentChips(settings: Settings): HTMLElement {
  return h('div', { class: 'agent-control-agents' },
    h('span', { class: 'set-name' }, 'Allowed agents'),
    h('div', { class: 'agent-chips', role: 'group', 'aria-label': 'Allowed agents' }, ...AGENT_CHOICES.map(({ key, label, kind }) => {
      const on = settings.agentStatus[key]
      return h('button', { class: 'agent-chip', type: 'button', id: `agent-status-${key}`, 'aria-pressed': String(on), onClick: () => setAgentStatus(key, !store.state.settings.agentStatus[key]) },
        agentMark(kind), label)
    })),
    h('p', { class: 'hint' }, 'Only these agents can use the dawsha agent command from their panes.'))
}

function controlOptions(settings: Settings): HTMLElement {
  return h('div', { class: 'agent-control-options', 'aria-label': 'Agent control options' },
    agentChips(settings),
    settingRow('agentControlAskOpen', settings),
    settingRow('agentControlAskPrompt', settings),
    skillBlock.el)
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
    on ? controlOptions(settings) : null, action)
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
