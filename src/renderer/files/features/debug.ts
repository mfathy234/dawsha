import { h } from '../../dom'
import { installDebugCommands } from '../debug/commands'
import { createConsole, createRunSlot } from '../debug/runPanel'
import { CONSOLE_ID, RUN_SLOTS, slotId } from '../debug/slots'
import { registerPanel } from '../panelRegistry'
import { registerSideView } from '../sideViewRegistry'

installDebugCommands()

for (let index = 0; index < RUN_SLOTS; index++) registerPanel({ id: slotId(index), order: 10 + index, create: (host) => createRunSlot(index, host) })
registerPanel({ id: CONSOLE_ID, order: 30, create: (host) => createConsole(host) })

registerSideView({
  id: 'debug',
  order: 10,
  create(host) {
    const el = h('div', { class: 'files-debug-view', hidden: true })
    let view: { setActive(on: boolean): void } | null = null
    let loading = false
    let wanted = false
    return {
      id: 'debug',
      label: 'Debug',
      el,
      activate(active) {
        wanted = active
        view?.setActive(active)
        if (!active || view || loading) return
        loading = true
        void import('../debug/debugView').then((module) => {
          view = module.mountDebugView(el, host)
          view.setActive(wanted)
        })
      }
    }
  }
})
