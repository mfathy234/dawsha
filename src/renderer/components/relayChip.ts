import { AGENT_NAMES } from '../../shared/agents'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { pendingSwitch } from '../relayActions'
import type { PaneView } from '../derive'
import { agentMark } from './agentMark'
import { openRelayMenu } from './relayMenu'
import './relay.css'

/** The header chip of a relay chat: the relay icon, the active agent and a caret that opens the switch menu. */
export class RelayChip {
  readonly el = h('button', { class: 'relay-chip', type: 'button', hidden: true, 'aria-haspopup': 'menu', 'aria-expanded': 'false' })
  private signature = ''

  constructor(private readonly paneId: string) {
    this.el.addEventListener('click', () => void openRelayMenu(this.el, this.paneId))
  }

  update(view: PaneView): void {
    const relay = view.pane.relay
    this.el.hidden = !relay
    if (!relay) return
    const next = pendingSwitch(this.paneId)
    const signature = `${relay.active}|${next ?? ''}`
    if (signature === this.signature) return
    this.signature = signature
    const name = AGENT_NAMES[relay.active]
    this.el.dataset.agent = relay.active
    this.el.style.setProperty('--relay-edge', `var(--ag-${relay.active}-bg)`)
    this.el.title = next ? `${name} is active. Switching to ${AGENT_NAMES[next]} when it finishes.` : `${name} is the active agent. Switch agent`
    this.el.setAttribute('aria-label', `Active agent: ${name}. Switch agent`)
    const mark = agentMark(relay.active)
    this.el.replaceChildren(...[icon(ICONS.relay), mark, h('span', { class: 'relay-chip-name' }, next ? `${name}, then ${AGENT_NAMES[next]}` : name), icon(ICONS.chevronDown)].filter((node): node is HTMLElement => node !== null))
  }
}
