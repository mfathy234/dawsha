import type { ExceptionFilter, ScopeInfo, SessionSnapshot, SourceBreakpoint, StackFrameInfo, ToolchainStatus } from '../../../shared/debug'
import { api } from '../../api'
import { confirmDialog } from '../../components/dialogs'
import { h, icon } from '../../dom'
import type { SideViewHost } from '../sideViewRegistry'
import { DEBUG_ICONS } from './icons'
import { patchBreakpointsAll } from './breakpointOps'
import { controlSession, restartApp, runConfiguration, runSelected, stopLatest } from './runApi'
import { relativeToFolder, repoPath, runtime } from './runtime'
import { debugStore } from './store'
import { VariablesTree } from './variablesTree'
import { breakpointHover } from './model'

const FRAME_PAGE = 20

const megabytes = (bytes: number): string => `${(bytes / 1024 / 1024).toFixed(1)} MB`

interface StopData {
  session: SessionSnapshot
  frames: StackFrameInfo[]
  total: number
  frameId: number | null
  scopes: ScopeInfo[]
  trees: VariablesTree[]
  watch: Map<string, string>
}

function surface(title: string, ...body: Array<Node | string | null>): HTMLElement {
  return h('div', { class: 'dbg-surface' }, h('h2', {}, title), ...body)
}

function tool(label: string, svg: string, onClick: () => void, className = '', disabled = false): HTMLButtonElement {
  const id = label.toLowerCase().replace(/[^a-z]+/g, '-')
  return h('button', { class: className, id: `dbg-${id}`, type: 'button', title: label, 'aria-label': label, disabled, onClick }, icon(svg))
}

/** The left-column Run & Debug view: start, the debug toolbar, call stack, variables, watch and breakpoints. */
class DebugView {
  private readonly head = h('div', { class: 'dbg-title' }, h('b', {}, 'Run & Debug'))
  private readonly body = h('div', { class: 'dbg-body' })
  private stop: StopData | null = null
  private ticket = 0
  private active = false
  private frame = 0
  private lastSnapshot: SessionSnapshot | null = null
  private readonly watchList: string[] = []
  private readonly collapsed = new Set<string>()
  private readonly dismissed = new Set<string>()
  private readonly hotLog = new Map<string, string>()
  private installed = new Set<string>()

  constructor(readonly el: HTMLElement, private readonly host: SideViewHost) {
    el.classList.add('dbg-view')
    el.append(this.head, this.body)
    debugStore.subscribe(() => this.schedule())
    debugStore.onHot((event) => {
      this.hotLog.set(event.appId, event.outcome === 'applied' ? `Applied${event.file ? ` ${event.file}` : ''}${event.ms ? ` in ${event.ms} ms` : ''}` : event.message)
      this.schedule()
    })
    this.render()
  }

  setActive(on: boolean): void {
    this.active = on
    if (on) this.render()
  }

  private schedule(): void {
    this.syncSession()
    this.autoRunAfterInstall()
    if (this.frame || !this.active) return
    this.frame = window.requestAnimationFrame(() => {
      this.frame = 0
      this.render()
    })
  }

  private autoRunAfterInstall(): void {
    for (const [id, install] of debugStore.installs) {
      if (install.state !== 'installed' || this.installed.has(id)) continue
      this.installed.add(id)
      const pending = debugStore.pending
      debugStore.pending = null
      if (pending) void runConfiguration(pending.configId, pending.mode)
    }
  }

  private syncSession(): void {
    const session = debugStore.session
    if (session === this.lastSnapshot) return
    this.lastSnapshot = session
    if (session?.state === 'paused') void this.onStop(session)
    else if (this.stop) {
      this.ticket++
      this.stop = null
      debugStore.frameId = null
      runtime.bridge?.setStop(null)
    }
  }

  private async onStop(session: SessionSnapshot): Promise<void> {
    const ticket = ++this.ticket
    const page = await api.debug.stack(session.id, 0).catch(() => ({ frames: [] as StackFrameInfo[], total: 0 }))
    if (ticket !== this.ticket) return
    const first = session.top ?? page.frames[0] ?? null
    this.stop = { session, frames: page.frames, total: page.total, frameId: first?.id ?? null, scopes: [], trees: [], watch: new Map() }
    if (first?.file && !first.external) this.host.openAt(repoPath(first.file), first.line)
    await this.loadFrame(first, ticket)
  }

  private async loadFrame(frame: StackFrameInfo | null, ticket: number): Promise<void> {
    const stop = this.stop
    if (!stop || ticket !== this.ticket) return
    stop.frameId = frame?.id ?? null
    debugStore.frameId = stop.frameId
    const scopes = frame ? await api.debug.scopes(stop.session.id, frame.id).catch(() => [] as ScopeInfo[]) : []
    if (ticket !== this.ticket) return
    stop.scopes = scopes
    stop.trees = scopes.filter((scope) => !scope.expensive).map((scope) => new VariablesTree(stop.session.id, (start) => api.debug.variables(stop.session.id, scope.ref, start)))
    await Promise.all(stop.trees.map((tree) => tree.load()))
    if (ticket !== this.ticket) return
    if (frame?.file) runtime.bridge?.setStop({ file: frame.file, line: frame.line }, stop.trees[0]?.items ?? [])
    await this.evaluateWatch(ticket)
    this.schedule()
  }

  private async evaluateWatch(ticket: number): Promise<void> {
    const stop = this.stop
    if (!stop) return
    const results = await Promise.all(this.watchList.map(async (expression) => {
      const result = await api.debug.evaluate(stop.session.id, stop.frameId, expression, 'watch').catch((error: Error) => ({ value: '', ref: 0, error: error.message }))
      return [expression, result.error ? `Error: ${result.error}` : result.value] as const
    }))
    if (ticket !== this.ticket) return
    stop.watch = new Map(results)
  }

  private section(id: string, title: string, count: number | string, content: () => HTMLElement): HTMLElement {
    const open = !this.collapsed.has(id)
    return h('div', { class: 'dbg-section', id: `dbg-section-${id}` },
      h('button', { class: 'dbg-section-head', type: 'button', 'aria-expanded': String(open), onClick: () => { open ? this.collapsed.add(id) : this.collapsed.delete(id); this.render() } },
        icon(DEBUG_ICONS.chevron), title, h('span', { class: 'dbg-count' }, String(count))),
      open ? content() : null)
  }

  private render(): void {
    const parts: Array<HTMLElement | null> = []
    const live = debugStore.live
    const app = live[live.length - 1] ?? null
    const session = debugStore.session
    parts.push(...this.banners())
    if (!app) parts.push(this.ready())
    else if (app.mode === 'hot') parts.push(this.hot(app.id, app.name, app.url))
    else if (app.status === 'building' || app.status === 'starting' || !session || session.state === 'starting') parts.push(this.starting(app.status, app.name, app.url))
    else {
      parts.push(h('div', { class: 'dbg-toolbar', role: 'toolbar', 'aria-label': 'Debug' }, ...this.toolbar(session)))
      if (session.state === 'paused' && this.stop) parts.push(...this.stopped(this.stop))
      else parts.push(surface('Running', h('p', {}, `${app.name} is running${app.url ? ` on ${app.url}` : ''}. Variables and the call stack appear when it pauses.`)))
    }
    if (!app || app.mode !== 'hot') parts.push(this.breakpoints())
    this.body.replaceChildren(...parts.filter((part): part is HTMLElement => part !== null))
  }

  private banners(): HTMLElement[] {
    const banners: HTMLElement[] = []
    if (debugStore.missing) banners.push(this.missing(debugStore.missing))
    for (const app of debugStore.live) {
      if (app.mode === 'debug' && app.restartNeeded && !this.dismissed.has(app.id)) {
        banners.push(h('div', { class: 'dbg-banner warn', id: 'dbg-restart-banner' }, icon(DEBUG_ICONS.warn),
          h('div', { class: 'dbg-banner-text' }, h('b', {}, 'Restart to apply'), h('small', {}, 'You saved a file while debugging. These changes cannot be applied to a running debug session.')),
          h('div', { class: 'dbg-row' },
            h('button', { class: 'btn primary', id: 'dbg-restart-now', type: 'button', onClick: () => void restartApp(app) }, 'Restart now'),
            h('button', { class: 'btn', id: 'dbg-restart-later', type: 'button', onClick: () => { this.dismissed.add(app.id); this.render() } }, 'Later'))))
      }
    }
    return banners
  }

  private missing(toolchain: ToolchainStatus): HTMLElement {
    const install = debugStore.installs.get(toolchain.id)
    const busy = install && (install.state === 'downloading' || install.state === 'verifying')
    const copy = h('p', {}, `Debugging needs ${toolchain.label} ${toolchain.version}. It downloads once into the app data folder and is checked against a pinned SHA-256 before it runs.`)
    if (!toolchain.platformSupported) return surface(`${toolchain.label} is not available here`, h('p', {}, toolchain.note ?? 'No debugger is available for this system.'))
    const state = busy
      ? h('div', { class: 'dbg-progress-box' }, h('div', { class: 'dbg-step on' }, h('span', { class: 'run-spin', 'aria-hidden': 'true' }), install!.state === 'verifying' ? 'Checking the download' : `Downloading ${Math.round(install!.percent)}%`),
        h('div', { class: 'dbg-progress', role: 'progressbar', 'aria-valuenow': String(Math.round(install!.percent)), 'aria-valuemin': '0', 'aria-valuemax': '100' }, h('i', { style: `width:${install!.percent}%` })),
        h('button', { class: 'btn', type: 'button', onClick: () => void api.debug.cancelInstall(toolchain.id) }, 'Cancel'))
      : h('div', {}, install?.state === 'failed' ? h('p', { class: 'field-error', role: 'alert' }, install.message ?? 'The download failed. Try again.') : null,
        h('div', { class: 'dbg-sizes' }, h('span', {}, h('b', {}, megabytes(toolchain.sizeBytes)), h('small', {}, 'download'))),
        h('div', { class: 'dbg-row' },
          h('button', { class: 'btn primary', id: 'dbg-install', type: 'button', onClick: () => void api.debug.installToolchain(toolchain.id).catch(() => undefined) }, 'Download and install'),
          h('button', { class: 'btn', id: 'dbg-not-now', type: 'button', onClick: () => { debugStore.missing = null; debugStore.pending = null; debugStore.notify() } }, 'Not now')))
    return h('div', { class: 'dbg-surface missing', id: 'dbg-missing' }, h('h2', {}, `The ${toolchain.label} debugger is not installed`), copy, state,
      h('p', { class: 'dbg-hint' }, 'Breakpoints stay saved and bind after install.'))
  }

  private ready(): HTMLElement {
    const config = debugStore.config
    const count = Object.values(debugStore.breakpoints).reduce((sum, list) => sum + list.length, 0)
    return h('div', {}, h('div', { class: 'dbg-row start' },
      h('button', { class: 'btn primary', id: 'dbg-start', type: 'button', disabled: !config?.canDebug, onClick: () => void runSelected('debug') }, icon(DEBUG_ICONS.play), 'Start debugging'),
      h('button', { class: 'btn', id: 'dbg-run', type: 'button', disabled: !config, onClick: () => void runSelected('run') }, 'Run without debugging')),
      h('p', { class: 'dbg-hint' }, config ? `${config.name}. ${count} ${count === 1 ? 'breakpoint is' : 'breakpoints are'} saved for this checkout. They bind once the debugger starts.` : 'Add a run configuration to start.'))
  }

  private starting(status: string, name: string, url?: string): HTMLElement {
    const steps = [`Build ${name}`, url ? `Launch on ${url}` : `Launch ${name}`, 'Attach the debugger']
    const at = status === 'building' ? 0 : 1
    return h('div', {}, h('div', { class: 'dbg-surface', id: 'dbg-starting' }, ...steps.map((label, index) => h('div', { class: `dbg-step ${index < at ? 'done' : index === at ? 'on' : ''}` },
      h('span', { class: 'dbg-step-mark' }, index < at ? '✓' : index === at ? h('span', { class: 'run-spin', 'aria-hidden': 'true' }) : null), label))),
      h('p', { class: 'dbg-hint' }, 'One build lane per checkout: nothing else builds while this runs.'))
  }

  private hot(appId: string, name: string, url?: string): HTMLElement {
    const last = this.hotLog.get(appId)
    return h('div', { id: 'dbg-hot' }, surface('Hot Reload', h('p', {}, `${name} runs with dotnet watch and no debugger, so breakpoints are off. Saved edits apply to the running app${url ? ` on ${url}` : ''}. It is a separate mode from debugging.`),
      last ? h('p', { class: 'dbg-hot-last' }, last) : null),
      h('p', { class: 'dbg-hint' }, 'To debug instead, choose Debug on the run bar. Attaching to a watched app runs it with Hot Reload off.'))
  }

  private toolbar(session: SessionSnapshot): HTMLElement[] {
    const paused = session.state === 'paused'
    return [
      paused ? tool('Continue', DEBUG_ICONS.play, () => void controlSession('continue'), 'go') : tool('Pause', DEBUG_ICONS.pause, () => void controlSession('pause')),
      tool('Step over', DEBUG_ICONS.over, () => void controlSession('stepOver'), '', !paused),
      tool('Step into', DEBUG_ICONS.into, () => void controlSession('stepInto'), '', !paused),
      tool('Step out', DEBUG_ICONS.out, () => void controlSession('stepOut'), '', !paused),
      tool('Restart', DEBUG_ICONS.restart, () => { const app = debugStore.live[debugStore.live.length - 1]; if (app) void restartApp(app) }),
      tool('Stop', DEBUG_ICONS.stop, () => void stopLatest(), 'stop')
    ]
  }

  private stopped(stop: StopData): HTMLElement[] {
    const parts: HTMLElement[] = []
    if (stop.session.description) parts.push(h('div', { class: 'dbg-banner warn' }, icon(DEBUG_ICONS.warn), h('div', { class: 'dbg-banner-text' }, h('b', {}, stop.session.reason === 'exception' ? 'Exception' : 'Paused'), h('small', {}, stop.session.description))))
    parts.push(this.section('vars', 'Variables', stop.trees.reduce((sum, tree) => sum + tree.items.length, 0), () => h('div', {}, ...stop.trees.map((tree, index) => h('div', {}, stop.scopes.filter((scope) => !scope.expensive)[index]?.name ? h('div', { class: 'dbg-scope' }, stop.scopes.filter((scope) => !scope.expensive)[index].name) : null, tree.el)))))
    parts.push(this.section('watch', 'Watch', this.watchList.length, () => this.watchBox(stop)))
    parts.push(this.section('stack', 'Call stack', 'Paused', () => this.stack(stop)))
    return parts
  }

  private watchBox(stop: StopData): HTMLElement {
    const input = h('input', { class: 'text-input', id: 'dbg-watch-input', type: 'text', placeholder: 'Add expression', 'aria-label': 'Add watch expression', autocomplete: 'off', spellcheck: 'false' })
    input.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' || !input.value.trim()) return
      this.watchList.push(input.value.trim())
      input.value = ''
      const ticket = this.ticket
      void this.evaluateWatch(ticket).then(() => this.render())
    })
    return h('div', { class: 'dbg-watch' },
      ...this.watchList.map((expression) => h('div', { class: 'dbg-watch-row', 'data-expression': expression },
        h('span', { class: 'dbg-var-name' }, expression), h('span', { class: 'dbg-var-value' }, stop.watch.get(expression) ?? '...'),
        h('button', { class: 'dbg-x', type: 'button', 'aria-label': `Remove watch ${expression}`, onClick: () => { this.watchList.splice(this.watchList.indexOf(expression), 1); this.render() } }, icon(DEBUG_ICONS.close)))),
      input)
  }

  private stack(stop: StopData): HTMLElement {
    const rows = stop.frames.map((frame) => h('button', { class: `dbg-frame${frame.id === stop.frameId ? ' current' : ''}${frame.external ? ' external' : ''}`, type: 'button', 'data-frame': String(frame.id),
      onClick: () => {
        void this.loadFrame(frame, this.ticket).then(() => this.render())
        if (frame.file && !frame.external) this.host.openAt(repoPath(frame.file), frame.line)
      } },
    h('b', {}, frame.name), h('span', {}, frame.file ? `${frame.file.split(/[\\/]/).pop()}:${frame.line}` : 'external code')))
    const more = stop.frames.length < stop.total
      ? h('button', { class: 'dbg-more', id: 'dbg-more-frames', type: 'button', onClick: () => void this.moreFrames(stop) }, `Load more (${stop.total - stop.frames.length} left)`)
      : null
    return h('div', { class: 'dbg-stack' }, ...rows, more)
  }

  private async moreFrames(stop: StopData): Promise<void> {
    const page = await api.debug.stack(stop.session.id, stop.frames.length).catch(() => null)
    if (!page || this.stop !== stop) return
    stop.frames = [...stop.frames, ...page.frames.slice(0, FRAME_PAGE)]
    stop.total = page.total
    this.render()
  }

  private breakpoints(): HTMLElement {
    const entries = Object.entries(debugStore.breakpoints).flatMap(([file, list]) => list.map((item) => ({ file, item })))
    const section = this.section('bps', 'Breakpoints', entries.length, () => h('div', { class: 'dbg-bps' },
      ...entries.map(({ file, item }) => this.breakpointRow(file, item)),
      this.exceptionRows(),
      entries.length ? h('button', { class: 'btn', id: 'dbg-remove-all', type: 'button', onClick: () => void this.removeAll(entries.length) }, icon(DEBUG_ICONS.trash), 'Remove all') : null))
    return section
  }

  private breakpointRow(file: string, item: SourceBreakpoint): HTMLElement {
    const unbound = debugStore.unverified.has(`${file}:${item.line}`)
    const box = h('input', { type: 'checkbox', checked: item.enabled, 'aria-label': `Enable breakpoint on ${file} line ${item.line}`, onChange: () => this.patch(file, item.line, { enabled: box.checked }) })
    return h('div', { class: 'dbg-bp', 'data-bp': `${file}:${item.line}` }, box,
      h('button', { class: 'dbg-bp-text', type: 'button', onClick: () => this.host.openAt(repoPath(file), item.line) }, h('b', {}, `${file.split('/').pop()}:${item.line}`), h('small', {}, `${breakpointHover(item)}${unbound ? ', not bound yet' : ''}`)),
      h('button', { class: 'dbg-x', type: 'button', 'aria-label': `Remove breakpoint on ${file} line ${item.line}`, onClick: () => this.remove(file, item.line) }, icon(DEBUG_ICONS.close)))
  }

  private patch(file: string, line: number, patch: Partial<SourceBreakpoint>): void {
    runtime.bridge?.setList(file, (debugStore.breakpoints[file] ?? []).map((item) => (item.line === line ? { ...item, ...patch } : item)))
  }

  private remove(file: string, line: number): void {
    runtime.bridge?.setList(file, (debugStore.breakpoints[file] ?? []).filter((item) => item.line !== line))
  }

  private async removeAll(count: number): Promise<void> {
    const sure = await confirmDialog({ title: `Remove ${count} ${count === 1 ? 'breakpoint' : 'breakpoints'}?`, body: 'Every breakpoint in this checkout is cleared, in all files.', confirmLabel: `Remove ${count} ${count === 1 ? 'breakpoint' : 'breakpoints'}` })
    if (sure) patchBreakpointsAll()
  }

  private exceptionRows(): HTMLElement {
    return h('div', { class: 'dbg-exceptions' }, ...debugStore.exceptions.map((filter: ExceptionFilter) => {
      const box = h('input', { type: 'checkbox', checked: filter.enabled, onChange: () => this.setException(filter.id, box.checked) })
      return h('label', { class: 'dbg-exception' }, box, filter.label)
    }))
  }

  private setException(id: string, enabled: boolean): void {
    debugStore.exceptions = debugStore.exceptions.map((filter) => (filter.id === id ? { ...filter, enabled } : filter))
    if (debugStore.folder) void api.debug.setExceptions(debugStore.folder, debugStore.exceptions.filter((filter) => filter.enabled).map((filter) => filter.id)).catch(() => undefined)
  }
}

export function mountDebugView(el: HTMLElement, host: SideViewHost): { setActive(on: boolean): void } {
  void relativeToFolder
  return new DebugView(el, host)
}
