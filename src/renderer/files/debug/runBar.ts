import type { RunApp, RunMode } from '../../../shared/debug'
import { api } from '../../api'
import { openContextMenu, type ContextEntry } from '../../components/contextMenu'
import { h, icon } from '../../dom'
import { DEBUG_ICONS } from './icons'
import { formatElapsed, groupConfigs, portOfUrl } from './model'
import { restartApp, runSelected, stopAll, stopApp, stopLatest, stopPortOwner, useNextPort } from './runApi'
import { runtime } from './runtime'
import { panelIdOf } from './slots'
import { debugStore } from './store'

export interface RunBarHost {
  visible(): boolean
  showPanel(id: string): void
}

const MODE_WORD: Record<RunMode, string> = { run: 'Running', debug: 'Debugging', hot: 'Hot Reload' }
const KIND_ICON = { net: DEBUG_ICONS.cube, node: DEBUG_ICONS.bolt, python: DEBUG_ICONS.play, docker: DEBUG_ICONS.cube, custom: DEBUG_ICONS.gear } as const
const TICK_MS = 1000

function button(label: string, svg: string, title: string, onClick: () => void, className = ''): HTMLButtonElement {
  return h('button', { class: `run-btn ${className}`.trim(), type: 'button', title, 'aria-label': title, onClick }, icon(svg), label ? h('span', { class: 'run-btn-label' }, label) : null)
}

/** The strip under the Files header: pick a configuration, run it, debug it or run it with Hot Reload, and watch what is running. */
export class RunBar {
  readonly el = h('div', { class: 'files-runbar', id: 'files-runbar', role: 'toolbar', 'aria-label': 'Run' })
  private readonly picker = h('button', { class: 'run-config', id: 'run-config', type: 'button', 'aria-haspopup': 'menu', 'aria-label': 'Run configuration', onClick: () => this.openConfigs() })
  private readonly run = button('Run', DEBUG_ICONS.play, 'Run (Ctrl+F5)', () => void runSelected('run'), 'go')
  private readonly debug = button('Debug', DEBUG_ICONS.bug, 'Debug (F5)', () => void runSelected('debug'))
  private readonly hot = button('Hot Reload', DEBUG_ICONS.bolt, 'Run with Hot Reload', () => void runSelected('hot'))
  private readonly status = h('div', { class: 'run-status', id: 'run-bar-status', 'aria-live': 'polite' })
  private timer: number | undefined
  private frame = 0

  constructor(private readonly host: RunBarHost) {
    this.run.id = 'run-go'
    this.debug.id = 'run-debug'
    this.hot.id = 'run-hot'
    this.el.append(this.picker, h('div', { class: 'run-group' }, this.run, this.debug, this.hot), this.status)
    debugStore.subscribe(() => this.schedule())
    document.addEventListener('visibilitychange', () => this.arm())
    this.render()
  }

  setVisible(): void {
    this.arm()
    if (this.host.visible()) this.schedule()
  }

  private schedule(): void {
    if (this.frame || !this.host.visible()) return
    this.frame = window.requestAnimationFrame(() => {
      this.frame = 0
      this.render()
    })
  }

  private arm(): void {
    window.clearTimeout(this.timer)
    this.timer = undefined
    if (!this.host.visible() || document.hidden || !debugStore.live.length) return
    this.tick()
    this.timer = window.setTimeout(() => this.arm(), TICK_MS)
  }

  private tick(): void {
    const now = Date.now()
    for (const node of this.status.querySelectorAll<HTMLElement>('[data-t]')) node.textContent = formatElapsed(now - Number(node.dataset.t))
  }

  private render(): void {
    const config = debugStore.config
    const live = debugStore.live
    const building = live.some((app) => app.status === 'building')
    this.picker.replaceChildren(
      icon(config ? KIND_ICON[config.kind] : DEBUG_ICONS.gear),
      h('span', { class: 'run-config-name' }, config?.name ?? 'No run configuration'),
      ...(config ? [h('small', { class: 'run-config-group' }, config.groupShort)] : []),
      icon(DEBUG_ICONS.chevron)
    )
    this.run.disabled = !config || building
    this.debug.disabled = !config?.canDebug || building
    this.hot.disabled = !config?.canHot || building
    this.status.replaceChildren(...this.statusParts().filter((part): part is Node => part !== null))
    this.arm()
  }

  private statusParts(): Array<Node | null> {
    const live = debugStore.live
    const last = live[live.length - 1]
    const failure = debugStore.failure
    if (last && last.status === 'building') return [this.building(last)]
    if (last) return this.running(last, live)
    if (debugStore.missing && !failure) return [h('div', { class: 'run-state bad', id: 'run-missing' }, icon(DEBUG_ICONS.warn), h('b', {}, 'Debugger not installed'), h('button', { class: 'run-link', type: 'button', onClick: () => runtime.host?.showDebugView() }, 'Install'))]
    if (failure?.kind === 'port') return this.portFailure(failure)
    if (failure?.kind === 'build') return [this.buildFailure(failure.appId, failure.problems.length)]
    if (failure?.kind === 'error') return [h('span', { class: 'run-state bad' }, icon(DEBUG_ICONS.warn), h('b', {}, 'Could not start'), h('span', {}, failure.message))]
    return []
  }

  private elapsed(app: RunApp): HTMLElement {
    return h('span', { class: 'run-time', 'data-t': String(app.startedAt) }, formatElapsed(Date.now() - app.startedAt))
  }

  private problemLink(app: RunApp): HTMLElement | null {
    const count = debugStore.problems.get(app.id)?.length ?? 0
    if (!count) return null
    return h('button', { class: 'run-link', type: 'button', onClick: () => this.openOutput(app) }, `${count} ${count === 1 ? 'problem' : 'problems'}`)
  }

  private building(app: RunApp): HTMLElement {
    return h('div', { class: 'run-state' },
      h('span', { class: 'run-spin', 'aria-hidden': 'true' }), h('b', {}, `Building ${app.name}`), this.elapsed(app), this.problemLink(app),
      button('Stop', DEBUG_ICONS.stop, 'Cancel the build (Shift+F5)', () => void stopApp(app), 'stop'))
  }

  private running(app: RunApp, live: RunApp[]): Array<Node | null> {
    const url = app.url
    return [
      h('div', { class: 'run-state', id: 'run-app' },
        h('b', { class: 'run-app-name' }, app.name), h('span', { class: 'run-mode' }, MODE_WORD[app.mode]),
        url ? h('a', { class: 'run-url', href: url, onClick: (event: Event) => { event.preventDefault(); void api.openExternal(url) } }, url) : null,
        this.elapsed(app), this.problemLink(app)),
      app.restartNeeded && app.mode === 'debug' ? h('button', { class: 'run-link warn', id: 'run-restart-apply', type: 'button', onClick: () => void restartApp(app) }, 'Restart to apply') : null,
      live.length > 1 ? h('button', { class: 'run-multi', id: 'run-multi', type: 'button', 'aria-haspopup': 'menu', onClick: (event: Event) => this.openRunning(event.currentTarget as HTMLElement) }, `${live.length} running`, icon(DEBUG_ICONS.chevron)) : null,
      button('Restart', DEBUG_ICONS.restart, 'Restart (Ctrl+Shift+F5)', () => void restartApp(app)),
      button('Stop', DEBUG_ICONS.stop, 'Stop (Shift+F5)', () => void stopLatest(), 'stop')
    ]
  }

  private portFailure(failure: { configId: string; port: number; owner: { pid: number; name: string; startedAt?: string } | null }): Array<Node | null> {
    const name = debugStore.configs.find((config) => config.id === failure.configId)?.app ?? 'the app'
    const owner = failure.owner ? `${failure.owner.name} (PID ${failure.owner.pid}${failure.owner.startedAt ? `, started ${failure.owner.startedAt}` : ''})` : ''
    return [
      h('div', { class: 'run-state bad', id: 'run-failure' }, icon(DEBUG_ICONS.warn), h('b', {}, `Could not start ${name}`), h('span', {}, `Port ${failure.port} is in use`), owner ? h('span', { class: 'run-owner' }, owner) : null),
      failure.owner ? h('button', { class: 'run-btn', id: 'run-free-port', type: 'button', onClick: () => void stopPortOwner() }, 'Stop that process') : null,
      h('button', { class: 'run-btn', id: 'run-next-port', type: 'button', onClick: () => void useNextPort() }, `Use port ${failure.port + 1}`)
    ]
  }

  private buildFailure(appId: string, count: number): HTMLElement {
    const app = debugStore.apps.find((entry) => entry.id === appId)
    return h('div', { class: 'run-state bad', id: 'run-failure' }, icon(DEBUG_ICONS.warn), h('b', {}, 'Build failed'),
      h('button', { class: 'run-link', type: 'button', onClick: () => app && this.openOutput(app) }, `${count} ${count === 1 ? 'error' : 'errors'}`))
  }

  openOutput(app: RunApp): void {
    const id = panelIdOf(app.id)
    if (id) this.host.showPanel(id)
  }

  private openRunning(anchor: HTMLElement): void {
    const live = debugStore.live
    const entries: ContextEntry[] = live.flatMap((app): ContextEntry[] => {
      const port = portOfUrl(app.url)
      return [
        { heading: `${app.name}${port ? `  ${app.url}` : ''}` },
        { label: `Stop ${app.name}`, run: () => void stopApp(app) },
        { label: `Open output of ${app.name}`, run: () => this.openOutput(app) }
      ]
    })
    openContextMenu({ x: 0, y: 0, anchor: anchor.getBoundingClientRect(), label: 'Running apps', returnFocus: anchor, entries: [...entries, 'separator', { label: 'Stop all', run: () => void stopAll() }] })
  }

  private openConfigs(): void {
    const entries: ContextEntry[] = []
    for (const group of groupConfigs(debugStore.configs)) {
      entries.push({ heading: group.group })
      for (const config of group.items) entries.push({ label: config.name, detail: config.url, current: config.id === debugStore.config?.id, run: () => debugStore.select(config.id) })
    }
    if (!entries.length) entries.push({ heading: debugStore.loaded || !debugStore.folder ? 'No run configurations found' : 'Looking for run configurations…' })
    entries.push({ heading: 'Manage' }, { label: 'Edit configurations...', run: () => void this.dialog(true) }, { label: 'Add configuration...', run: () => void this.dialog(false) })
    openContextMenu({ x: 0, y: 0, anchor: this.picker.getBoundingClientRect(), label: 'Run configuration', returnFocus: this.picker, entries })
  }

  private async dialog(edit: boolean): Promise<void> {
    const { openConfigDialog } = await import('./configDialog')
    openConfigDialog(edit)
  }
}
