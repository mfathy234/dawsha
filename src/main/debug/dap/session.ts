import { DEBUG_LIMITS, type DebugControl, type DebugEvent, type EvalResult, type ExceptionFilter, type OutputCategory, type ScopeInfo, type SessionSnapshot, type SourceBreakpoint, type StackFrameInfo, type StackPage, type VariablePage } from '../../../shared/debug'
import type { DebugLaunchRequest } from '../types'
import { DapClient, type DapEvent } from './client'
import { toAbsolutePath, toRepoPath } from './paths'
import type { AdapterTransport } from './transport'
import { capValue } from './values'

export interface SessionDeps {
  open(spec: DebugLaunchRequest['adapter']): Promise<AdapterTransport>
  emit(event: DebugEvent): void
  output(appId: string, category: OutputCategory, text: string): void
  /** Called once when the session is over, after its last event. */
  done(sessionId: string): void
}

interface Link {
  client: DapClient
  transport: AdapterTransport
  caps: Record<string, any>
  threadId?: number
  child: boolean
  ready: boolean
  initialized: Promise<void>
  gotInitialized(): void
}

const STOP_GRACE_MS = 3000
const EXCEPTION_ALIASES: Record<string, string[]> = {
  all: ['all', 'raised', 'thrown'],
  uncaught: ['uncaught', 'userUnhandled', 'user-unhandled', 'unhandled']
}

const CATEGORY: Record<string, OutputCategory> = { stdout: 'stdout', stderr: 'stderr', important: 'important', console: 'console' }

/** One debug session: the adapter connection (plus js-debug style child connections) and the state the UI sees. */
export class DebugSession {
  private state: SessionSnapshot['state'] = 'starting'
  private reason: string | undefined
  private description: string | undefined
  private top: StackFrameInfo | null = null
  private links: Link[] = []
  private breakpoints: Map<string, SourceBreakpoint[]>
  private exceptions: ExceptionFilter[]
  private ended = false
  private expandFlat = new Set<number>()
  private quiet = false

  constructor(readonly id: string, private readonly request: DebugLaunchRequest, private readonly deps: SessionDeps) {
    this.breakpoints = new Map(Object.entries(request.breakpoints))
    this.exceptions = request.exceptions
  }

  snapshot(): SessionSnapshot {
    const { id, request } = this
    return { id, appId: request.appId, folder: request.folder, name: request.name, state: this.state, ...(this.target?.threadId !== undefined ? { threadId: this.target.threadId } : {}), ...(this.reason ? { reason: this.reason } : {}), top: this.top, ...(this.description ? { description: this.description } : {}) }
  }

  private get main(): Link | undefined { return this.links.find((link) => !link.child) }
  private get target(): Link | undefined { return [...this.links].reverse().find((link) => link.child && link.ready) ?? this.main }

  private publish(): void { this.deps.emit({ type: 'session', session: this.snapshot() }) }

  async start(): Promise<SessionSnapshot> {
    this.publish()
    try { await this.begin() } catch (error) {
      await this.finish()
      throw error
    }
    return this.snapshot()
  }

  private stoppedMeanwhile(): Error {
    return new Error('The debug session was stopped before it started.')
  }

  private async begin(): Promise<void> {
    const transport = await this.deps.open(this.request.adapter)
    if (this.ended) {
      await Promise.resolve(transport.close()).catch(() => undefined)
      throw this.stoppedMeanwhile()
    }
    const link = this.attach(transport, false)
    this.links = [link]
    try {
      link.caps = await link.client.request('initialize', {
        clientID: 'dawsha', clientName: 'Dawsha', adapterID: this.request.family, locale: 'en',
        linesStartAt1: true, columnsStartAt1: true, pathFormat: 'path',
        supportsVariableType: true, supportsVariablePaging: true, supportsRunInTerminalRequest: false, supportsStartDebuggingRequest: true
      })
      if (this.ended) throw this.stoppedMeanwhile()
      const launched = link.client.request(this.request.request, this.request.args, 120_000)
      const failed = launched.then(() => new Promise<never>(() => {}))
      failed.catch(() => {})
      await Promise.race([link.initialized, failed])
      if (this.ended) throw this.stoppedMeanwhile()
      await this.configure(link)
      if (this.ended) throw this.stoppedMeanwhile()
      await launched
      if (this.ended) throw this.stoppedMeanwhile()
    } catch (error) {
      const tail = transport.tail().trim()
      throw new Error(`${(error as Error).message}${tail ? ` ${tail}` : ''}`.trim())
    }
    if (this.state === 'starting') {
      this.state = 'running'
      this.publish()
    }
  }

  private attach(transport: AdapterTransport, child: boolean): Link {
    const client = new DapClient(transport)
    let gotInitialized: () => void = () => {}
    const initialized = new Promise<void>((resolve) => { gotInitialized = resolve })
    const link: Link = { client, transport, caps: {}, child, ready: false, initialized, gotInitialized }
    client.onEvent((event) => void this.onEvent(link, event))
    client.onReverse('runInTerminal', () => { throw new Error('runInTerminal is not supported.') })
    client.onReverse('startDebugging', (args) => {
      void this.startChild(link, args).catch((error: Error) => this.deps.output(this.request.appId, 'console', `${error.message}\n`))
    })
    client.onClose(() => {
      if (this.quiet) return
      if (!link.child) void this.finish()
      else void this.childEnded(link)
    })
    return link
  }

  private async configure(link: Link): Promise<void> {
    for (const [file, items] of this.breakpoints) await this.sendBreakpoints(link, file, items)
    await this.sendExceptions(link)
    if (link.caps.supportsConfigurationDoneRequest) await link.client.request('configurationDone', {})
    link.ready = true
  }

  private async startChild(parent: Link, args: Record<string, any>): Promise<void> {
    const transport = await parent.transport.sibling()
    if (!transport) throw new Error('This adapter cannot open child sessions.')
    const link = this.attach(transport, true)
    this.links.push(link)
    try {
      link.caps = await link.client.request('initialize', { clientID: 'dawsha', clientName: 'Dawsha', adapterID: this.request.family, linesStartAt1: true, columnsStartAt1: true, pathFormat: 'path', supportsVariableType: true, supportsVariablePaging: true, supportsRunInTerminalRequest: false, supportsStartDebuggingRequest: true })
      const begun = link.client.request(args.request === 'launch' ? 'launch' : 'attach', args.configuration ?? {}, 120_000)
      const failed = begun.then(() => new Promise<never>(() => {}))
      failed.catch(() => {})
      await Promise.race([link.initialized, failed])
      await this.configure(link)
      await begun
    } catch (error) {
      this.links = this.links.filter((entry) => entry !== link)
      link.client.close()
      throw error
    }
    if (this.state !== 'paused') {
      this.state = 'running'
      this.publish()
    }
  }

  private async childEnded(link: Link): Promise<void> {
    this.links = this.links.filter((entry) => entry !== link)
    if (!this.links.some((entry) => entry.child)) await this.finish()
  }

  private async onEvent(link: Link, event: DapEvent): Promise<void> {
    const { body } = event
    switch (event.event) {
      case 'initialized': link.gotInitialized(); break
      case 'output': {
        if (body.category === 'telemetry' || typeof body.output !== 'string') break
        this.deps.output(this.request.appId, CATEGORY[body.category] ?? 'console', body.output)
        break
      }
      case 'stopped': await this.onStopped(link, body); break
      case 'continued':
        this.top = null
        this.state = 'running'
        this.publish()
        break
      case 'breakpoint': this.onBreakpointEvent(body); break
      case 'terminated': if (link.child) await this.childEnded(link); else if (!this.links.some((entry) => entry.child)) await this.finish(); break
    }
  }

  private async onStopped(link: Link, body: Record<string, any>): Promise<void> {
    link.threadId = typeof body.threadId === 'number' ? body.threadId : link.threadId ?? 1
    this.reason = typeof body.reason === 'string' ? body.reason : undefined
    this.description = typeof body.description === 'string' ? body.description : typeof body.text === 'string' ? body.text : undefined
    this.expandFlat.clear()
    this.state = 'paused'
    this.top = null
    try {
      const page = await this.framesOf(link, 0, 1)
      this.top = page.frames[0] ?? null
    } catch { this.top = null }
    this.publish()
  }

  private onBreakpointEvent(body: Record<string, any>): void {
    const bp = body.breakpoint
    const path = bp?.source?.path
    if (!path || typeof bp.line !== 'number') return
    this.deps.emit({ type: 'breakpoints', folder: this.request.folder, file: toRepoPath(this.request.root, path), items: [{ line: bp.line, verified: !!bp.verified, ...(bp.message ? { message: String(bp.message) } : {}) }] })
  }

  private async sendBreakpoints(link: Link, file: string, items: SourceBreakpoint[]): Promise<void> {
    const active = items.filter((item) => item.enabled).sort((a, b) => a.line - b.line)
    const path = toAbsolutePath(this.request.root, file)
    const result = await link.client.request<{ breakpoints?: Array<Record<string, any>> }>('setBreakpoints', {
      source: { path },
      breakpoints: active.map((item) => ({ line: item.line, ...(item.condition ? { condition: item.condition } : {}), ...(item.hitCondition ? { hitCondition: item.hitCondition } : {}), ...(item.logMessage ? { logMessage: item.logMessage } : {}) })),
      sourceModified: false
    })
    const answers = result.breakpoints ?? []
    this.deps.emit({ type: 'breakpoints', folder: this.request.folder, file: toRepoPath(this.request.root, path), items: active.map((item, index) => ({ line: typeof answers[index]?.line === 'number' ? answers[index].line : item.line, verified: answers[index]?.verified !== false, ...(answers[index]?.message ? { message: String(answers[index].message) } : {}) })) })
  }

  private async sendExceptions(link: Link): Promise<void> {
    const offered: string[] = (link.caps.exceptionBreakpointFilters ?? []).map((entry: { filter: string }) => entry.filter)
    const filters = this.exceptions.filter((entry) => entry.enabled).map((entry) => (offered.length ? EXCEPTION_ALIASES[entry.id]?.find((alias) => offered.includes(alias)) ?? (offered.includes(entry.id) ? entry.id : null) : entry.id)).filter((id): id is string => !!id)
    await link.client.request('setExceptionBreakpoints', { filters })
  }

  async setBreakpoints(file: string, items: SourceBreakpoint[]): Promise<void> {
    if (items.length) this.breakpoints.set(file, items)
    else this.breakpoints.delete(file)
    for (const link of this.links.filter((entry) => entry.ready)) await this.sendBreakpoints(link, file, items).catch(() => {})
  }

  async setExceptions(filters: ExceptionFilter[]): Promise<void> {
    this.exceptions = filters
    for (const link of this.links.filter((entry) => entry.ready)) await this.sendExceptions(link).catch(() => {})
  }

  async control(control: DebugControl): Promise<void> {
    const link = this.target
    if (!link) return
    const thread = { threadId: link.threadId ?? 1 }
    const resume = (): void => {
      this.top = null
      this.reason = undefined
      this.description = undefined
      this.state = 'running'
      this.expandFlat.clear()
      this.publish()
    }
    switch (control) {
      case 'continue': await link.client.request('continue', thread); resume(); break
      case 'pause': await link.client.request('pause', thread); break
      case 'stepOver': await link.client.request('next', thread); resume(); break
      case 'stepInto': await link.client.request('stepIn', thread); resume(); break
      case 'stepOut': await link.client.request('stepOut', thread); resume(); break
      case 'restart': await this.restart(); break
      case 'stop': await this.stop(); break
    }
  }

  private async restart(): Promise<void> {
    const main = this.main
    if (main?.caps.supportsRestartRequest) {
      await main.client.request('restart', { arguments: this.request.args })
      return
    }
    this.quiet = true
    for (const link of this.links) link.client.close()
    this.links = []
    this.quiet = false
    this.state = 'starting'
    this.top = null
    this.publish()
    await this.begin()
  }

  async stop(): Promise<void> {
    const main = this.main
    if (main && !main.client.isClosed) {
      await main.client.request('disconnect', { restart: false, terminateDebuggee: this.request.request === 'launch' }, STOP_GRACE_MS).catch(() => {})
    }
    await this.finish()
  }

  private async finish(): Promise<void> {
    if (this.ended) return
    this.ended = true
    this.state = 'ended'
    this.top = null
    const links = this.links
    this.links = []
    const closing = links.map((link) => link.client.close())
    this.publish()
    this.deps.done(this.id)
    await Promise.allSettled(closing)
  }

  private async framesOf(link: Link, start: number, levels: number): Promise<StackPage> {
    const body = await link.client.request<{ stackFrames?: Array<Record<string, any>>; totalFrames?: number }>('stackTrace', { threadId: link.threadId ?? 1, startFrame: start, levels })
    const list = body.stackFrames ?? []
    const frames = list.map((frame): StackFrameInfo => {
      const path: string | undefined = frame.source?.path
      const file = path ? toRepoPath(this.request.root, path) : null
      return { id: frame.id, name: String(frame.name ?? ''), file, line: frame.line ?? 0, column: frame.column ?? 0, ...(path && file === path ? { external: true as const } : {}) }
    })
    const total = typeof body.totalFrames === 'number' ? body.totalFrames : start + frames.length + (frames.length === levels ? 1 : 0)
    return { frames, total }
  }

  stack(start: number): Promise<StackPage> {
    const link = this.target
    if (!link) return Promise.resolve({ frames: [], total: 0 })
    return this.framesOf(link, start, DEBUG_LIMITS.framesPerPage)
  }

  async scopes(frameId: number): Promise<ScopeInfo[]> {
    const body = await this.need().client.request<{ scopes?: Array<Record<string, any>> }>('scopes', { frameId })
    return (body.scopes ?? []).map((scope) => ({ name: String(scope.name), ref: scope.variablesReference, expensive: !!scope.expensive }))
  }

  async variables(ref: number, start: number): Promise<VariablePage> {
    const count = DEBUG_LIMITS.variablesPerPage
    const body = await this.need().client.request<{ variables?: Array<Record<string, any>> }>('variables', { variablesReference: ref, start, count: count + 1 })
    let list = body.variables ?? []
    if (list.length > count + 1) this.expandFlat.add(ref)
    if (this.expandFlat.has(ref)) list = list.slice(start, start + count + 1)
    const items = list.slice(0, count).map((entry) => {
      const capped = capValue(String(entry.value ?? ''))
      return { name: String(entry.name), value: capped.value, ...(entry.type ? { type: String(entry.type) } : {}), ref: entry.variablesReference ?? 0, ...(capped.truncated ? { truncated: true as const } : {}) }
    })
    return { items, hasMore: list.length > count }
  }

  async evaluate(frameId: number | null, expression: string, context: 'watch' | 'repl' | 'hover'): Promise<EvalResult> {
    try {
      const body = await this.need().client.request<Record<string, any>>('evaluate', { expression, context, ...(frameId === null ? {} : { frameId }) })
      const capped = capValue(String(body.result ?? ''))
      return { value: capped.value, ...(body.type ? { type: String(body.type) } : {}), ref: body.variablesReference ?? 0, ...(capped.truncated ? { truncated: true } : {}) }
    } catch (error) {
      return { value: '', ref: 0, error: (error as Error).message }
    }
  }

  private need(): Link {
    const link = this.target
    if (!link) throw new Error('The debug session is not running.')
    return link
  }
}
