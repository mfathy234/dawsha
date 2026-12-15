import { h, icon } from '../../dom'
import { DEBUG_ICONS } from './icons'
import { controlSession, restartApp, stopLatest } from './runApi'
import { debugStore } from './store'

function tool(label: string, svg: string, onClick: () => void, className = '', disabled = false): HTMLButtonElement {
  const id = label.toLowerCase().replace(/[^a-z]+/g, '-')
  return h('button', { class: className, id: `dbg-${id}`, type: 'button', title: label, 'aria-label': label, disabled, onClick }, icon(svg))
}

const restart = (title: string, className = ''): HTMLButtonElement =>
  tool(title, DEBUG_ICONS.restart, () => { const app = debugStore.live[debugStore.live.length - 1]; if (app) void restartApp(app) }, className)

/** The floating controls over the editor while an app runs under the debugger or with Hot Reload. */
export class DebugBar {
  readonly el = h('div', { class: 'dbar', id: 'debug-bar', role: 'toolbar', 'aria-label': 'Debug', hidden: true })
  private frame = 0

  constructor(private readonly visible: () => boolean) {
    debugStore.subscribe(() => this.schedule())
  }

  setVisible(): void {
    this.schedule()
  }

  private schedule(): void {
    if (this.frame) return
    this.frame = window.requestAnimationFrame(() => {
      this.frame = 0
      this.render()
    })
  }

  private render(): void {
    const app = debugStore.live[debugStore.live.length - 1]
    const session = debugStore.session
    const parts = this.visible() && app ? this.parts(app.mode, app.status, app.restartNeeded === true, session?.state ?? null) : []
    this.el.hidden = parts.length === 0
    this.el.setAttribute('aria-label', app?.mode === 'hot' ? 'Hot Reload' : 'Debug')
    this.el.replaceChildren(...parts)
  }

  private parts(mode: string, status: string, restartNeeded: boolean, state: string | null): HTMLElement[] {
    const stop = tool('Stop', DEBUG_ICONS.stop, () => void stopLatest(), 'st')
    if (mode === 'hot') return [h('span', { class: 'lbl' }, icon(DEBUG_ICONS.bolt), 'Hot Reload, no debugger'), restart('Restart'), stop]
    if (mode !== 'debug') return []
    if (status === 'building' || status === 'starting' || !state || state === 'starting') return [h('span', { class: 'lbl' }, h('span', { class: 'run-spin', 'aria-hidden': 'true' }), 'Starting'), stop]
    const paused = state === 'paused'
    if (restartNeeded) return [tool('Pause', DEBUG_ICONS.pause, () => void controlSession('pause')), restart('Restart to apply changes', 'hot'), stop]
    return [
      paused ? tool('Continue', DEBUG_ICONS.cont, () => void controlSession('continue'), 'go') : tool('Pause', DEBUG_ICONS.pause, () => void controlSession('pause')),
      tool('Step over', DEBUG_ICONS.over, () => void controlSession('stepOver'), '', !paused),
      tool('Step into', DEBUG_ICONS.into, () => void controlSession('stepInto'), '', !paused),
      tool('Step out', DEBUG_ICONS.out, () => void controlSession('stepOut'), '', !paused),
      restart('Restart'),
      stop
    ]
  }
}
