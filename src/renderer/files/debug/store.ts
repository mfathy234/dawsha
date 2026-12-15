import type {
  BuildProblem,
  DebugEvent,
  ExceptionFilter,
  HotReloadEvent,
  PortOwner,
  RunApp,
  RunConfig,
  RunMode,
  SessionSnapshot,
  SourceBreakpoint,
  ToolchainId,
  ToolchainStatus
} from '../../../shared/debug'
import { DEFAULT_EXCEPTION_FILTERS } from '../../../shared/debug'
import { api } from '../../api'
import { chosenConfig, liveApps } from './model'
import { reportBuildProblems } from './problemsBridge'
import { normalizeFolder } from '../../../shared/folderKey'

export type RunFailure =
  | { kind: 'port'; configId: string; mode: RunMode; port: number; owner: PortOwner | null }
  | { kind: 'build'; appId: string; problems: BuildProblem[] }
  | { kind: 'error'; message: string }

export interface InstallState {
  state: 'downloading' | 'verifying' | 'installed' | 'failed'
  percent: number
  message?: string
}

export interface OutputChunk {
  appId: string
  text: string
  seq: number
  category: string
}

type Listener = () => void

/** What the Run bar, the panel tabs and the Run & Debug view all read. Output and hot reload events have their own listeners so a burst of text never re-renders them. */
class DebugStore {
  folder: string | null = null
  configs: RunConfig[] = []
  warnings: string[] = []
  selected: string | null = null
  apps: RunApp[] = []
  sessions = new Map<string, SessionSnapshot>()
  breakpoints: Record<string, SourceBreakpoint[]> = {}
  exceptions: ExceptionFilter[] = DEFAULT_EXCEPTION_FILTERS
  problems = new Map<string, BuildProblem[]>()
  failure: RunFailure | null = null
  missing: ToolchainStatus | null = null
  toolchains: ToolchainStatus[] = []
  installs = new Map<ToolchainId, InstallState>()
  unverified = new Set<string>()
  frameId: number | null = null
  pending: { configId: string; mode: RunMode } | null = null
  private readonly listeners = new Set<Listener>()
  private readonly outputListeners = new Set<(chunk: OutputChunk) => void>()
  private readonly hotListeners = new Set<(event: HotReloadEvent) => void>()
  private unsubscribe: (() => void) | null = null
  private loading = 0
  /** False from a folder change until its configurations have arrived, so the menu can say it is still looking. */
  loaded = false

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  onOutput(listener: (chunk: OutputChunk) => void): () => void {
    this.outputListeners.add(listener)
    return () => this.outputListeners.delete(listener)
  }

  onHot(listener: (event: HotReloadEvent) => void): () => void {
    this.hotListeners.add(listener)
    return () => this.hotListeners.delete(listener)
  }

  notify(): void {
    for (const listener of this.listeners) listener()
  }

  get config(): RunConfig | null {
    return chosenConfig(this.configs, this.selected)
  }

  get live(): RunApp[] {
    return liveApps(this.apps, this.folder)
  }

  sessionOf(appId: string): SessionSnapshot | null {
    return this.sessions.get(this.apps.find((app) => app.id === appId)?.sessionId ?? '') ?? null
  }

  /** The debug session of this checkout that is not over, newest first. */
  get session(): SessionSnapshot | null {
    const sessions = this.live.flatMap((app) => (app.sessionId ? [this.sessions.get(app.sessionId)] : [])).filter((entry): entry is SessionSnapshot => !!entry && entry.state !== 'ended')
    return sessions[sessions.length - 1] ?? null
  }

  /** Starts listening to main. Safe to call twice; does nothing when main has no debug service. */
  start(): void {
    if (this.unsubscribe || typeof api.debug?.onEvent !== 'function') return
    this.unsubscribe = api.debug.onEvent((event) => this.apply(event))
    void api.debug.apps().then((apps) => this.setApps(apps)).catch(() => undefined)
  }

  setApps(apps: RunApp[]): void {
    this.apps = apps
    const ids = new Set(apps.map((app) => app.id))
    for (const id of [...this.problems.keys()]) if (!ids.has(id)) this.problems.delete(id)
    this.notify()
  }

  async setFolder(folder: string | null): Promise<void> {
    if (folder === this.folder) return
    if (folder !== null && this.folder !== null && normalizeFolder(folder) === normalizeFolder(this.folder)) { this.folder = folder; return }
    this.folder = folder
    this.failure = null
    this.configs = []
    this.loaded = false
    this.breakpoints = {}
    this.selected = null
    this.notify()
    if (!folder || typeof api.debug?.configs !== 'function') return
    await Promise.all([this.loadConfigs(), this.loadBreakpoints()])
  }

  async loadConfigs(): Promise<void> {
    const folder = this.folder
    if (!folder || typeof api.debug?.configs !== 'function') return
    const ticket = ++this.loading
    const list = await api.debug.configs(folder).catch(() => null)
    if (ticket !== this.loading || folder !== this.folder) return
    if (!list) { this.loaded = true; this.notify(); return }
    this.setList(list.configs, list.warnings, list.selected)
  }

  setList(configs: RunConfig[], warnings: string[], selected: string | null): void {
    this.configs = configs
    this.loaded = true
    this.warnings = warnings
    this.selected = selected
    this.notify()
  }

  async loadBreakpoints(): Promise<void> {
    const folder = this.folder
    if (!folder || typeof api.debug?.breakpoints !== 'function') return
    const saved = await api.debug.breakpoints(folder).catch(() => null)
    if (!saved || folder !== this.folder) return
    this.breakpoints = saved.files
    this.exceptions = saved.exceptions.length ? saved.exceptions : DEFAULT_EXCEPTION_FILTERS
    this.notify()
  }

  setBreakpointList(file: string, items: SourceBreakpoint[]): void {
    const next = { ...this.breakpoints }
    if (items.length) next[file] = items
    else delete next[file]
    this.breakpoints = next
    this.notify()
  }

  select(id: string): void {
    this.selected = id
    this.failure = null
    if (this.folder && typeof api.debug?.selectConfig === 'function') void api.debug.selectConfig(this.folder, id).catch(() => undefined)
    this.notify()
  }

  fail(failure: RunFailure | null): void {
    this.failure = failure
    this.notify()
  }

  apply(event: DebugEvent): void {
    switch (event.type) {
      case 'apps':
        this.setApps(event.apps)
        break
      case 'session':
        this.sessions = new Map(this.sessions).set(event.session.id, event.session)
        this.notify()
        break
      case 'output':
        for (const listener of this.outputListeners) listener({ appId: event.appId, text: event.text, seq: event.seq, category: event.category })
        break
      case 'build':
        this.problems.set(event.appId, event.problems)
        reportBuildProblems(this.apps.find((app) => app.id === event.appId)?.configId ?? event.appId, event.problems)
        this.notify()
        break
      case 'hot':
        for (const listener of this.hotListeners) listener(event.hot)
        break
      case 'breakpoints': {
        if (event.folder !== this.folder) break
        const next = new Set([...this.unverified].filter((key) => !key.startsWith(`${event.file}:`)))
        for (const item of event.items) if (!item.verified) next.add(`${event.file}:${item.line}`)
        this.unverified = next
        this.notify()
        break
      }
      case 'toolchain':
        this.installs = new Map(this.installs).set(event.id, { state: event.state, percent: event.percent, message: event.message })
        if (event.state === 'installed' && this.missing?.id === event.id) this.missing = null
        this.notify()
        break
    }
  }
}

export const debugStore = new DebugStore()
