import type { Readable, Writable } from 'node:stream'
import { CancellationTokenSource, createMessageConnection, StreamMessageReader, StreamMessageWriter, type MessageConnection } from 'vscode-jsonrpc/node'
import { LSP_IDLE_MS, LSP_MAX_HEAVY_SERVERS, type LspDiagnostic, type LspServerState } from '../../shared/lsp'
import { CLIENT_CAPABILITIES } from './capabilities'
import { capReply } from './limits'
import type { HostEvent, HostMessage, HostReply, HostRequest, ServerSpec } from './protocol'
import { applyContentChanges, normalizeUri } from './text'

export interface ServerTransport {
  input: Readable
  output: Writable
  kill(): void | Promise<void>
  pid?: number
  onExit(listener: (code: number | null, stderr: string) => void): void
}

export type Launch = (spec: ServerSpec) => ServerTransport

export interface HostOptions {
  launch: Launch
  emit(message: HostMessage): void
  idleMs?: number
  maxPerLanguage?: number
  /** How long a request may run before it is cancelled. */
  requestMs?: number
  /** How long `initialize` may take. */
  startMs?: number
  /** How long a server gets to answer `shutdown` before it is killed. */
  stopMs?: number
}

interface Doc { uri: string; languageId: string; version: number; text: string; open: boolean; refs: number }

interface Entry {
  spec: ServerSpec
  state: LspServerState
  message?: string
  docs: Map<string, Doc>
  lastUsed: number
  idle?: ReturnType<typeof setTimeout>
  conn?: MessageConnection
  transport?: ServerTransport
  ready?: Promise<void>
  generation: number
  sync: 0 | 1 | 2
  warmed: boolean
  sawProgress: boolean
  progress: Map<string, string>
  requests: Map<number, CancellationTokenSource>
  crashes: number[]
  tempLocks: Map<string, Promise<void>>
}

const LOAD_GRACE_MS = 10_000
const MAX_DIAGNOSTICS = 500
const CRASH_WINDOW_MS = 60_000
const MAX_CRASHES = 3
const REQUEST_CANCELLED = -32800
const CONTENT_MODIFIED = -32801

const rootName = (path: string): string => path.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || 'Project'
const rootUri = (path: string): string => `file:///${path.replace(/\\/g, '/').replace(/^\/+/, '').split('/').map(encodeURIComponent).join('/').replace(/^([A-Za-z])%3A/, '$1:')}`

/** Runs in the language utility process: one JSON-RPC connection per server, documents kept open, requests concurrent and cancellable. */
export function createLspHost(options: HostOptions) {
  const { launch, emit } = options
  const idleMs = options.idleMs ?? LSP_IDLE_MS
  const maxPerLanguage = options.maxPerLanguage ?? LSP_MAX_HEAVY_SERVERS
  const requestMs = options.requestMs ?? 30_000
  const startMs = options.startMs ?? 120_000
  const stopMs = options.stopMs ?? 1000
  const entries = new Map<string, Entry>()
  const requestOwners = new Map<number, Entry>()
  let quietSent = false

  function setState(entry: Entry, state: LspServerState, message?: string): void {
    if (entry.state === state && entry.message === message) return
    entry.state = state
    entry.message = message
    emit({ event: 'state', key: entry.spec.id, state, ...(message ? { message } : {}) })
  }

  function checkQuiet(): void {
    const busy = [...entries.values()].some((entry) => entry.conn || entry.docs.size > 0)
    if (busy) { quietSent = false; return }
    if (!quietSent) { quietSent = true; emit({ event: 'quiet' }) }
  }

  function touch(entry: Entry): void {
    entry.lastUsed = Date.now()
    clearTimeout(entry.idle)
    if (!entry.conn) return
    entry.idle = setTimeout(() => { void stopServer(entry, 'idle', 'Stopped after 10 minutes without use.') }, idleMs)
    entry.idle.unref?.()
  }

  function entryFor(spec: ServerSpec): Entry {
    let entry = entries.get(spec.id)
    if (!entry) {
      entry = { spec, state: 'idle', docs: new Map(), lastUsed: Date.now(), generation: 0, sync: 2, warmed: false, sawProgress: false, progress: new Map(), requests: new Map(), crashes: [], tempLocks: new Map() }
      entries.set(spec.id, entry)
    } else entry.spec = spec
    quietSent = false
    return entry
  }

  function sendOpen(entry: Entry, uri: string, doc: Doc): void {
    entry.conn?.sendNotification('textDocument/didOpen', { textDocument: { uri, languageId: doc.languageId, version: doc.version, text: doc.text } })
  }

  function evictFor(entry: Entry): void {
    const live = [...entries.values()].filter((other) => other !== entry && other.spec.language === entry.spec.language && other.conn)
    live.sort((a, b) => a.lastUsed - b.lastUsed)
    while (live.length >= maxPerLanguage) {
      const victim = live.shift()
      if (victim) void stopServer(victim, 'stopped', 'Stopped to free memory for another project.')
    }
  }

  function reopenDocs(entry: Entry): void {
    if (!entry.spec.reopenAfterLoad || !entry.conn) return
    for (const doc of entry.docs.values()) {
      entry.conn.sendNotification('textDocument/didClose', { textDocument: { uri: doc.uri } })
      sendOpen(entry, doc.uri, doc)
    }
  }

  function updateLoading(entry: Entry): void {
    if (entry.state !== 'ready' && entry.state !== 'loading') return
    if (entry.warmed) return
    if (entry.progress.size > 0) setState(entry, 'loading', [...entry.progress.values()][0])
    else if (entry.sawProgress) { entry.warmed = true; reopenDocs(entry); setState(entry, 'ready') }
  }

  function awaitLoad(entry: Entry, generation: number): void {
    if (entry.sawProgress && entry.progress.size === 0) { entry.warmed = true; reopenDocs(entry); setState(entry, 'ready'); return }
    setState(entry, 'loading', entry.progress.size ? [...entry.progress.values()][0] : 'Loading project')
    const timer = setTimeout(() => {
      if (entry.generation === generation && !entry.sawProgress && entry.state === 'loading') { entry.warmed = true; setState(entry, 'ready') }
    }, LOAD_GRACE_MS)
    timer.unref?.()
  }

  function wire(entry: Entry, conn: MessageConnection): void {
    conn.onNotification('textDocument/publishDiagnostics', (params: { uri: string; diagnostics: LspDiagnostic[] }) => {
      const doc = entry.docs.get(normalizeUri(params.uri))
      if (!doc) return
      emit({ event: 'diagnostics', key: entry.spec.id, uri: doc.uri, diagnostics: params.diagnostics.slice(0, MAX_DIAGNOSTICS) })
    })
    conn.onNotification('$/progress', (params: { token: string | number; value?: { kind?: string; title?: string; message?: string } }) => {
      const token = String(params.token)
      if (params.value?.kind === 'begin') entry.sawProgress = true
      if (params.value?.kind === 'begin') entry.progress.set(token, [params.value.title, params.value.message].filter(Boolean).join(': ') || 'Loading')
      else if (params.value?.kind === 'end') entry.progress.delete(token)
      else if (params.value?.kind === 'report' && params.value.message && entry.progress.has(token)) entry.progress.set(token, `${entry.progress.get(token)?.split(': ')[0]}: ${params.value.message}`)
      updateLoading(entry)
    })
    conn.onRequest((method: string, params: unknown) => {
      if (method === 'workspace/configuration') return ((params as { items?: unknown[] } | undefined)?.items ?? []).map(() => null)
      if (method === 'workspace/workspaceFolders') return [{ uri: rootUri(entry.spec.rootPath), name: rootName(entry.spec.rootPath) }]
      if (method === 'workspace/applyEdit') return { applied: false }
      if (method === 'window/showDocument') return { success: false }
      return null
    })
    conn.onNotification(() => undefined)
    conn.onError(() => undefined)
    conn.onClose(() => undefined)
  }

  function start(entry: Entry): Promise<void> {
    if (entry.ready) return entry.ready
    const generation = ++entry.generation
    entry.warmed = false
    entry.sawProgress = false
    entry.progress.clear()
    const ready = (async (): Promise<void> => {
      evictFor(entry)
      setState(entry, 'starting')
      const transport = launch(entry.spec)
      const conn = createMessageConnection(new StreamMessageReader(transport.input), new StreamMessageWriter(transport.output))
      entry.transport = transport
      entry.conn = conn
      if (transport.pid) emit({ event: 'process', pid: transport.pid })
      transport.onExit((code, stderr) => handleExit(entry, generation, code, stderr))
      wire(entry, conn)
      conn.listen()
      const initialize = conn.sendRequest('initialize', {
        processId: process.pid,
        clientInfo: { name: 'Dawsha' },
        rootUri: rootUri(entry.spec.rootPath),
        rootPath: entry.spec.rootPath,
        workspaceFolders: [{ uri: rootUri(entry.spec.rootPath), name: rootName(entry.spec.rootPath) }],
        capabilities: CLIENT_CAPABILITIES,
        initializationOptions: entry.spec.initializationOptions
      }) as Promise<{ capabilities?: { textDocumentSync?: number | { change?: number } } }>
      let timer: ReturnType<typeof setTimeout> | undefined
      const limit = new Promise<never>((_resolve, reject) => { timer = setTimeout(() => reject(new Error('The language server did not start in time.')), startMs) })
      const result = await Promise.race([initialize, limit]).finally(() => clearTimeout(timer))
      if (entry.generation !== generation) throw new Error('The language server was stopped.')
      const sync = result.capabilities?.textDocumentSync
      entry.sync = (typeof sync === 'number' ? sync : sync?.change ?? 2) as 0 | 1 | 2
      conn.sendNotification('initialized', {})
      for (const note of entry.spec.afterInitialize ?? []) conn.sendNotification(note.method, note.params)
      for (const doc of entry.docs.values()) sendOpen(entry, doc.uri, doc)
      if (entry.spec.reportsLoad) awaitLoad(entry, generation)
      else setState(entry, 'ready')
      updateLoading(entry)
      touch(entry)
    })()
    entry.ready = ready
    ready.catch((error: unknown) => {
      if (entry.generation !== generation) return
      void teardown(entry, 'error', error instanceof Error ? error.message : 'The language server could not start.')
    })
    return ready
  }

  function handleExit(entry: Entry, generation: number, code: number | null, stderr: string): void {
    if (entry.generation !== generation) return
    const now = Date.now()
    entry.crashes = [...entry.crashes.filter((at) => now - at < CRASH_WINDOW_MS), now]
    const looping = entry.crashes.length >= MAX_CRASHES
    const detail = stderr.trim().split(/\r?\n/).filter(Boolean).slice(-1)[0]
    void teardown(entry, looping ? 'error' : 'stopped', looping ? 'The language server keeps stopping. Restart it from the status bar.' : `The language server stopped${code ? ` (exit ${code})` : ''}.${detail ? ` ${detail.slice(0, 160)}` : ''}`)
  }

  async function teardown(entry: Entry, state: LspServerState, message: string): Promise<void> {
    entry.generation++
    clearTimeout(entry.idle)
    const { conn, transport } = entry
    entry.conn = undefined
    entry.transport = undefined
    entry.ready = undefined
    for (const source of entry.requests.values()) source.cancel()
    setState(entry, state, message)
    if (conn) {
      try {
        await Promise.race([conn.sendRequest('shutdown'), new Promise((resolve) => setTimeout(resolve, stopMs))])
      } catch { /* the process is already gone */ }
      try { conn.dispose() } catch { /* already disposed */ }
    }
    try { await transport?.kill() } catch { /* already gone */ }
    if (transport?.pid) emit({ event: 'process', pid: transport.pid, gone: true })
    checkQuiet()
  }

  function stopServer(entry: Entry, state: LspServerState, message: string): Promise<void> {
    return teardown(entry, state, message)
  }

  function replyOf(id: number, error: unknown): HostReply {
    const code = (error as { code?: number } | null)?.code
    if (code === REQUEST_CANCELLED || code === CONTENT_MODIFIED) return { id, ok: false, error: 'The request was cancelled.', cancelled: true }
    return { id, ok: false, error: error instanceof Error ? error.message.slice(0, 300) : 'The language server could not answer.' }
  }

  function openDoc(entry: Entry, uri: string, languageId: string, version: number, text: string, permanent: boolean): void {
    const existing = entry.docs.get(normalizeUri(uri))
    if (existing) {
      if (permanent) {
        const changed = existing.text !== text
        existing.version = version
        existing.text = text
        existing.open = true
        if (changed && entry.conn && entry.sync !== 0) entry.conn.sendNotification('textDocument/didChange', { textDocument: { uri, version }, contentChanges: [{ text }] })
      } else existing.refs++
      return
    }
    const doc: Doc = { uri, languageId, version, text, open: permanent, refs: permanent ? 0 : 1 }
    entry.docs.set(normalizeUri(uri), doc)
    if (entry.conn && (entry.state === 'ready' || entry.state === 'loading')) sendOpen(entry, uri, doc)
  }

  function closeDoc(entry: Entry, uri: string): void {
    const doc = entry.docs.get(normalizeUri(uri))
    if (!doc) return
    if (doc.refs > 0) { doc.open = false; return }
    entry.docs.delete(normalizeUri(uri))
    entry.conn?.sendNotification('textDocument/didClose', { textDocument: { uri: doc.uri } })
    emit({ event: 'diagnostics', key: entry.spec.id, uri: doc.uri, diagnostics: [] })
  }

  async function request(message: Extract<HostRequest, { op: 'request' }>): Promise<HostReply> {
    const entry = entryFor(message.spec)
    if (entry.crashes.length >= MAX_CRASHES && entry.state === 'error') return { id: message.id, ok: false, error: 'The language server is not running.' }
    touch(entry)
    const source = new CancellationTokenSource()
    entry.requests.set(message.id, source)
    requestOwners.set(message.id, entry)
    const timer = setTimeout(() => source.cancel(), message.timeoutMs ?? requestMs)
    let borrowed = false
    let release: () => void = () => undefined
    try {
      if (message.temp) {
        const previous = entry.tempLocks.get(message.temp.uri) ?? Promise.resolve()
        const mine = new Promise<void>((resolve) => { release = resolve })
        entry.tempLocks.set(message.temp.uri, previous.then(() => mine))
        await previous
      }
      if (message.temp && !entry.docs.get(normalizeUri(message.temp.uri))?.open) {
        openDoc(entry, message.temp.uri, message.temp.languageId, 1, message.temp.text, false)
        borrowed = true
      }
      await start(entry)
      if (source.token.isCancellationRequested) return { id: message.id, ok: false, error: 'The request was cancelled.', cancelled: true }
      const cancelled = new Promise<never>((_resolve, reject) => { source.token.onCancellationRequested(() => reject(Object.assign(new Error('The request was cancelled.'), { code: REQUEST_CANCELLED }))) })
      const result = await Promise.race([entry.conn!.sendRequest(message.method, message.params, source.token), cancelled])
      const capped = capReply(message.method, result ?? null)
      return { id: message.id, ok: true, result: capped.result, ...(capped.truncated ? { truncated: true } : {}) }
    } catch (error) {
      return replyOf(message.id, error)
    } finally {
      clearTimeout(timer)
      source.dispose()
      entry.requests.delete(message.id)
      requestOwners.delete(message.id)
      release()
      if (borrowed && message.temp) {
        const doc = entry.docs.get(normalizeUri(message.temp.uri))
        if (doc) { doc.refs = Math.max(0, doc.refs - 1); if (!doc.open && doc.refs === 0) closeDoc(entry, message.temp.uri) }
      }
    }
  }

  async function handle(message: HostRequest): Promise<HostReply> {
    switch (message.op) {
      case 'open': {
        const entry = entryFor(message.spec)
        touch(entry)
        openDoc(entry, message.uri, message.languageId, message.version, message.text, true)
        if (!entry.conn && !(entry.crashes.length >= MAX_CRASHES && entry.state === 'error')) void start(entry).catch(() => undefined)
        return { id: message.id, ok: true, result: { state: entry.state, message: entry.message } }
      }
      case 'ensure': {
        const entry = entryFor(message.spec)
        touch(entry)
        if (!entry.conn && !(entry.crashes.length >= MAX_CRASHES && entry.state === 'error')) void start(entry).catch(() => undefined)
        return { id: message.id, ok: true, result: { state: entry.state } }
      }
      case 'change': {
        const entry = entries.get(message.key)
        const doc = entry?.docs.get(normalizeUri(message.uri))
        if (!entry || !doc) return { id: message.id, ok: false, error: 'The document is not open.' }
        doc.text = applyContentChanges(doc.text, message.changes)
        doc.version = message.version
        touch(entry)
        if (entry.conn && entry.sync !== 0 && (entry.state === 'ready' || entry.state === 'loading')) {
          const contentChanges = entry.sync === 2 ? message.changes : [{ text: doc.text }]
          entry.conn.sendNotification('textDocument/didChange', { textDocument: { uri: message.uri, version: message.version }, contentChanges })
        }
        return { id: message.id, ok: true, result: null }
      }
      case 'close': {
        const entry = entries.get(message.key)
        if (entry) { closeDoc(entry, message.uri); touch(entry); checkQuiet() }
        return { id: message.id, ok: true, result: null }
      }
      case 'request': return request(message)
      case 'cancel': {
        requestOwners.get(message.target)?.requests.get(message.target)?.cancel()
        return { id: message.id, ok: true, result: null }
      }
      case 'restart': {
        const entry = entries.get(message.key)
        if (!entry) return { id: message.id, ok: true, result: null }
        entry.crashes = []
        if (message.spec?.id === message.key) entry.spec = message.spec
        await stopServer(entry, 'stopped', 'Restarting the language server.')
        if (entry.docs.size > 0) void start(entry).catch(() => undefined)
        return { id: message.id, ok: true, result: { state: entry.state } }
      }
      case 'stop': {
        const entry = entries.get(message.key)
        if (entry) { await stopServer(entry, 'stopped', 'Stopped.'); entries.delete(message.key); checkQuiet() }
        return { id: message.id, ok: true, result: null }
      }
      case 'shutdown': {
        await dispose()
        return { id: message.id, ok: true, result: null }
      }
    }
    return { id: (message as { id: number }).id, ok: false, error: 'Unknown language host request.' }
  }

  let disposing: Promise<void> | undefined
  function dispose(): Promise<void> {
    disposing ??= Promise.all([...entries.values()].map((entry) => stopServer(entry, 'stopped', 'Stopped.'))).then(() => { entries.clear(); disposing = undefined })
    return disposing
  }

  return {
    handle,
    dispose,
    state: (key: string): LspServerState | undefined => entries.get(key)?.state,
    liveServers: (): string[] => [...entries.values()].filter((entry) => entry.conn).map((entry) => entry.spec.id)
  }
}

export type LspHost = ReturnType<typeof createLspHost>
export type { HostEvent }
