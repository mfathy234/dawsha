import { devPortsStore } from '../devPorts/devPortsStore'
import { portsBody, portsKey } from '../devPorts/portsView'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import type { AppState } from '../state'
import type { HomeWidgetView } from './homeWidgets'

/** Home's Dev ports widget: every dev server listening on this computer, grouped by the session that started it. Reads ports only while it is on screen. */
export class PortsWidget implements HomeWidgetView {
  readonly body = h('div', { class: 'hw-body dp-widget' })
  readonly tools = [h('button', { type: 'button', class: 'btn ghost small hw-tool hw-tool-collapse', title: 'Refresh', 'aria-label': 'Refresh', onClick: () => void devPortsStore.refresh() }, icon(ICONS.refresh), h('span', { class: 'hw-tool-label' }, 'Refresh'))]
  private held = false
  private signature = ''
  private stopListening: (() => void) | null = null
  private last: AppState | null = null

  update(state: AppState, visible: boolean): void {
    this.last = state
    if (visible !== this.held) {
      this.held = visible
      this.stopListening?.()
      this.stopListening = visible ? devPortsStore.listen(() => { if (this.last) this.paint(this.last) }) : null
      devPortsStore.hold(visible)
    }
    if (visible) this.paint(state)
  }

  private paint(state: AppState): void {
    const key = portsKey(state, {})
    if (key === this.signature) return
    this.signature = key
    this.body.replaceChildren(...portsBody(state, {}, { empty: 'No dev servers running.', emptyHint: 'Servers you start in a session show up here with their address.' }))
  }
}
