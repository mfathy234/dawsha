import { AGENT_CONTROL_POWERS } from '../../shared/agentStatusGroups'
import { h } from '../dom'
import { confirmDialog } from './dialogs'

export const confirmAgentControl = (): Promise<boolean> => confirmDialog({
  title: 'Let agents control Dawsha?', confirmLabel: 'Turn on agent control', danger: false,
  body: 'An agent running in a Dawsha pane will be able to:',
  content: h('div', { class: 'agent-control-powers' },
    h('ul', {}, ...AGENT_CONTROL_POWERS.map(power => h('li', {}, power))),
    h('p', {}, 'You choose next which agents may, and whether each of these asks you first. Both questions are on by default.'))
})
