import { pathToFileURL } from 'node:url'
import {
  LSP_REQUEST_METHODS, lspLanguageFor, lspLanguageIdFor,
  type LspChangeRequest, type LspCloseRequest, type LspDiagnosticsEvent, type LspLanguage, type LspOpenRequest, type LspReply, type LspRequest, type LspState, type LspStateEvent
} from '../../shared/lsp'
import type { InstallResult } from '../codeNav/csharp'
import { killRunTree } from '../runCommands/processes'
import type { HostClient } from './hostClient'
import type { HostEvent, ServerSpec } from './protocol'
import type { Detection } from './servers'
import { applyContentChanges } from './text'

export const MAX_DOCUMENT_CHARS = 2 * 1024 * 1024

export type ResolvedFile = { ok: true; full: string; rel: string } | { ok: false; error: string }

export interface LspServiceDeps {
  host: HostClient
  detect(language: LspLanguage, folder: string, file: string): Promise<Detection>
  resolveFile(folder: string, path: string): Promise<ResolvedFile>
  readText(folder: string, rel: string): Promise<string | null>
  /** Path of a file relative to the project root, or null when it is outside. */
  relative(folder: string, full: string): Promise<string | null>
  installCsharp(): Promise<InstallResult>
  emitDiagnostics(event: LspDiagnosticsEvent): void
  emitState(event: LspStateEvent): void
  /** Ends a process tree by pid; used on quit for servers the language process did not close. */
  kill?: (pid: number) => Promise<void>
}

interface Doc { folder: string; rel: string; full: string; uri: string; language: LspLanguage; version: number; spec?: ServerSpec; text?: string }
interface KeyInfo { folder: string; language: LspLanguage; label: string }

const WORKSPACE_METHODS = new Set(['workspace/symbol', 'workspace/executeCommand', 'completionItem/resolve', 'codeAction/resolve', 'callHierarchy/incomingCalls', 'callHierarchy/outgoingCalls'])
const methods = new Set<string>(LSP_REQUEST_METHODS)
const docKey = (folder: string, rel: string): string => `${folder}\0${rel}`
const stateKey = (folder: string, language: LspLanguage): string => `${folder}\0${language}`

/** Main's language service: validates what the renderer sends, picks the server for a file and relays to the host. */
export function createLspService(deps: LspServiceDeps) {
  const docs = new Map<string, Doc>()
  const byUri = new Map<string, Doc>()
  const keys = new Map<string, KeyInfo>()
  const states = new Map<string, LspState>()
  const detections = new Map<string, Promise<Detection>>()
  const inflight = new Map<number, number>()
  const cancelled = new Set<number>()
  const stateListeners = new Set<(event: LspStateEvent) => void>()

  const uriKey = (key: string, uri: string): string => `${key}\0${uri}`

  function remember(folder: string, language: LspLanguage, state: LspState): LspState {
    states.set(stateKey(folder, language), state)
    const event = { folder, ...state }
    deps.emitState(event)
    for (const listener of stateListeners) listener(event)
    return state
  }

  function detection(language: LspLanguage, folder: string, full: string): Promise<Detection> {
    const slot = `${language}\0${folder}\0${language === 'csharp' ? full.replace(/[\\/][^\\/]*$/, '') : ''}`
    let found = detections.get(slot)
    if (!found) { found = deps.detect(language, folder, full); detections.set(slot, found) }
    return found
  }

  function missing(folder: string, language: LspLanguage, found: Extract<Detection, { ok: false }>): LspState {
    return remember(folder, language, { language, state: 'missing', message: found.message, canInstall: found.canInstall })
  }

  deps.host.onEvent((event: HostEvent) => {
    if (event.event === 'diagnostics') {
      const doc = byUri.get(uriKey(event.key, event.uri))
      if (doc) deps.emitDiagnostics({ folder: doc.folder, path: doc.rel, diagnostics: event.diagnostics })
      return
    }
    if (event.event === 'state') {
      const targets = event.key === '*' ? [...keys.values()] : keys.has(event.key) ? [keys.get(event.key) as KeyInfo] : []
      for (const info of targets) {
        remember(info.folder, info.language, { language: info.language, state: event.state, server: info.label, ...(event.message ? { message: event.message } : {}) })
      }
      if (event.key === '*' && event.state === 'stopped') void resyncOpenDocuments()
    }
  })

  let resyncing = false
  /** The language process died and the next call forks a new one that knows no document: send every open document's current text again. */
  async function resyncOpenDocuments(): Promise<void> {
    if (resyncing) return
    resyncing = true
    try {
      for (const doc of [...docs.values()]) {
        if (!doc.spec || doc.text === undefined || docs.get(docKey(doc.folder, doc.rel)) !== doc) continue
        await deps.host.call({ op: 'open', spec: doc.spec, uri: doc.uri, languageId: lspLanguageIdFor(doc.rel), version: doc.version, text: doc.text })
      }
    } finally {
      resyncing = false
    }
  }

  async function open(request: LspOpenRequest): Promise<LspState | null> {
    const language = lspLanguageFor(request.path)
    if (!language || request.text.length > MAX_DOCUMENT_CHARS) return null
    const target = await deps.resolveFile(request.folder, request.path)
    if (!target.ok) return null
    const found = await detection(language, request.folder, target.full)
    const doc: Doc = { folder: request.folder, rel: request.path, full: target.full, uri: pathToFileURL(target.full).href, language, version: request.version, text: request.text }
    docs.set(docKey(request.folder, request.path), doc)
    if (!found.ok) {
      return missing(request.folder, language, found)
    }
    doc.spec = found.spec
    keys.set(found.spec.id, { folder: request.folder, language, label: found.spec.label })
    byUri.set(uriKey(found.spec.id, doc.uri), doc)
    const reply = await deps.host.call({ op: 'open', spec: found.spec, uri: doc.uri, languageId: lspLanguageIdFor(request.path), version: request.version, text: request.text })
    const known = states.get(stateKey(request.folder, language))
    if (reply.ok && !known) return remember(request.folder, language, { language, state: 'starting', server: found.spec.label })
    return known ?? { language, state: 'starting', server: found.spec.label }
  }

  function change(request: LspChangeRequest): void {
    const doc = docs.get(docKey(request.folder, request.path))
    if (!doc) return
    doc.version = request.version
    if (doc.text !== undefined) doc.text = applyContentChanges(doc.text, request.changes)
    if (!doc.spec) return
    deps.host.post({ op: 'change', key: doc.spec.id, uri: doc.uri, version: request.version, changes: request.changes })
  }

  function close(request: LspCloseRequest): void {
    const slot = docKey(request.folder, request.path)
    const doc = docs.get(slot)
    if (!doc) return
    docs.delete(slot)
    if (doc.spec) {
      byUri.delete(uriKey(doc.spec.id, doc.uri))
      deps.host.post({ op: 'close', key: doc.spec.id, uri: doc.uri })
    }
  }

  async function run(folder: string, rel: string, method: string, params: unknown, requestId: number | null, options: { text?: string; timeoutMs?: number } = {}): Promise<LspReply> {
    if (!methods.has(method)) return { ok: false, error: 'This language request is not supported.' }
    const language = lspLanguageFor(rel)
    if (!language) return { ok: false, error: 'No language server serves this file.' }
    const known = docs.get(docKey(folder, rel))
    const target = known ? { ok: true as const, full: known.full, rel } : await deps.resolveFile(folder, rel)
    if (!target.ok) return { ok: false, error: target.error }
    let spec = known?.spec
    if (!spec) {
      const found = await detection(language, folder, target.full)
      if (!found.ok) { missing(folder, language, found); return { ok: false, error: found.message } }
      spec = found.spec
      keys.set(spec.id, { folder, language, label: spec.label })
    }
    const uri = known?.uri ?? pathToFileURL(target.full).href
    const workspaceWide = WORKSPACE_METHODS.has(method)
    let temp: { uri: string; languageId: string; text: string } | undefined
    if (!workspaceWide && !known) {
      const text = options.text ?? await deps.readText(folder, rel)
      if (text === null || text.length > MAX_DOCUMENT_CHARS) return { ok: false, error: 'Cannot read this file as text.' }
      temp = { uri, languageId: lspLanguageIdFor(rel), text }
    }
    const body = workspaceWide ? params : { ...(params && typeof params === 'object' ? params : {}), textDocument: { uri } }
    if (requestId !== null && cancelled.delete(requestId)) return { ok: false, error: 'The request was cancelled.', cancelled: true }
    const started = deps.host.start({ op: 'request', key: spec.id, spec, method, params: body, ...(options.timeoutMs ? { timeoutMs: options.timeoutMs } : {}), ...(temp ? { temp } : {}) })
    if (requestId !== null) inflight.set(requestId, started.id)
    try {
      const reply = await started.reply
      return reply.ok ? { ok: true, result: reply.result, ...(reply.truncated ? { truncated: true } : {}) } : { ok: false, error: reply.error, ...(reply.cancelled ? { cancelled: true } : {}) }
    } finally {
      if (requestId !== null) inflight.delete(requestId)
    }
  }

  async function ensure(folder: string, path: string): Promise<LspState | null> {
    const language = lspLanguageFor(path)
    if (!language) return null
    const target = await deps.resolveFile(folder, path)
    if (!target.ok) return null
    const found = await detection(language, folder, target.full)
    if (!found.ok) return missing(folder, language, found)
    keys.set(found.spec.id, { folder, language, label: found.spec.label })
    await deps.host.call({ op: 'ensure', spec: found.spec })
    return states.get(stateKey(folder, language)) ?? remember(folder, language, { language, state: 'starting', server: found.spec.label })
  }

  return {
    open,
    ensure,
    change,
    close,
    request: (request: LspRequest): Promise<LspReply> => run(request.folder, request.path, request.method, request.params, request.requestId),
    /** For code navigation: asks about a file whether or not the editor has it open; `text` is what to open it with when it is not. */
    ask: (folder: string, rel: string, method: string, params: unknown, text?: string, timeoutMs?: number): Promise<LspReply> => run(folder, rel, method, params, null, { text, timeoutMs }),
    cancel(requestId: number): void {
      const target = inflight.get(requestId)
      if (target !== undefined) deps.host.post({ op: 'cancel', target })
      else { cancelled.add(requestId); setTimeout(() => cancelled.delete(requestId), 5000).unref?.() }
    },
    async state(folder: string, path: string): Promise<LspState | null> {
      const language = lspLanguageFor(path)
      if (!language) return null
      const known = states.get(stateKey(folder, language))
      if (known) return known
      const target = await deps.resolveFile(folder, path)
      if (!target.ok) return null
      const found = await detection(language, folder, target.full)
      return found.ok ? { language, state: 'idle', server: found.spec.label } : { language, state: 'missing', message: found.message, canInstall: found.canInstall }
    },
    async restart(folder: string, path: string): Promise<LspState | null> {
      const language = lspLanguageFor(path)
      if (!language) return null
      for (const slot of [...detections.keys()]) if (slot.startsWith(`${language}\0${folder}\0`)) detections.delete(slot)
      const target = await deps.resolveFile(folder, path)
      const fresh = target.ok ? await detection(language, folder, target.full) : null
      for (const [key, info] of [...keys]) {
        if (info.folder !== folder || info.language !== language) continue
        await deps.host.call(fresh?.ok && fresh.spec.id === key ? { op: 'restart', key, spec: fresh.spec } : { op: 'stop', key })
      }
      await reopenMissing(language)
      return await ensure(folder, path)
    },
    async install(): Promise<InstallResult> {
      const result = await deps.installCsharp()
      if (result.ok) { for (const slot of [...detections.keys()]) if (slot.startsWith('csharp\0')) detections.delete(slot); await reopenMissing('csharp') }
      return result
    },
    onState(listener: (event: LspStateEvent) => void): () => void {
      stateListeners.add(listener)
      return () => { stateListeners.delete(listener) }
    },
    stateOf: (folder: string, language: LspLanguage): LspState | undefined => states.get(stateKey(folder, language)),
    dispose(): void { deps.host.dispose(); docs.clear(); byUri.clear(); keys.clear(); states.clear() },
    /** On a confirmed quit: servers get a moment to exit cleanly, then the language process is killed. */
    async shutdown(): Promise<void> {
      await (deps.host.shutdown?.() ?? Promise.resolve())
      const survivors = deps.host.serverPids?.() ?? []
      deps.host.dispose()
      await Promise.allSettled(survivors.map((pid) => (deps.kill ?? killRunTree)(pid)))
    }
  }

  async function reopenMissing(language: LspLanguage): Promise<void> {
    for (const doc of [...docs.values()]) {
      if (doc.language !== language || doc.spec || doc.text === undefined) continue
      const found = await detection(language, doc.folder, doc.full)
      if (!found.ok) continue
      docs.delete(docKey(doc.folder, doc.rel))
      await open({ folder: doc.folder, path: doc.rel, version: doc.version, text: doc.text })
    }
  }
}

export type LspService = ReturnType<typeof createLspService>
