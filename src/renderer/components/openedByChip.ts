import { AGENT_NAMES } from '../../shared/agents'
import { focusPane } from '../actions'
import { h } from '../dom'
import { store, type PaneState } from '../state'
import { agentMark } from './agentMark'
import './agentControl.css'

type OpenedBy = NonNullable<PaneState['openedBy']>

/** "opened by Claude": the pane header chip for a pane an agent started. It is a button that jumps to that agent. */
export class OpenedByChip {
  readonly el = h('button', { class: 'chip chip-from chip-opened', type: 'button', hidden: true, onClick: () => this.jump() })
  private openedBy: OpenedBy | undefined

  update(openedBy: OpenedBy | undefined): void {
    this.openedBy = openedBy
    this.el.hidden = !openedBy
    if (!openedBy) return this.el.replaceChildren()
    this.el.replaceChildren('opened by ', agentMark(openedBy.agent) ?? '', ` ${AGENT_NAMES[openedBy.agent]}`)
    this.el.title = `Opened by ${openedBy.name} through dawsha agent. Click to go to it.`
  }

  private jump(): void {
    const id = this.openedBy?.paneId
    if (id && store.state.panes.some((pane) => pane.id === id)) focusPane(id)
  }
}

/** The sidebar row's extra line for a pane an agent opened. */
export const openedByLine = (openedBy: OpenedBy | undefined): HTMLElement | null =>
  openedBy ? h('span', { class: 'sess-opby' }, `opened by ${AGENT_NAMES[openedBy.agent]}`) : null
