import { randomUUID } from 'node:crypto'
import { copyFile, rm, writeFile } from 'node:fs/promises'
import { basename } from 'node:path'
import type { HttpApi } from '../../shared/http/api'
import { STORED_BODY_CAP, type ApprovalAnswer, type CookieRow, type HistoryEntry, type HttpApproval, type HttpRequest, type HttpResponse, type SaveFileRequest, type ScriptLog, type Scripts, type SendRequest, type SendResult, type StoredResponse, type Workspace } from '../../shared/http/types'
import { maskSecrets, resolveRequest } from '../../shared/http/variables'
import { newRequest, sanitizeRequest } from '../../shared/http/formatHelpers'
import { approvalRisk } from './risk'
import { confineRequestFiles } from './agentFiles'
import { HttpApprovalManager } from './approval'
import { runScript, type ScriptInput } from './scripts'
import { sendHttp } from './transport'
import { workspaceSecrets } from './secrets'
import { applyScriptOutput, hasScopeChanges, hasScripts, mergeScriptScopes, oauthFields, requestFiles, requestForScripts, saveOAuthToken, scriptChain, scriptInput, scriptSecrets, trustEntry, validOAuthToken } from './exchange'
import { ToolsService } from './tools'
import type { HttpServiceDeps } from './workspace'
import type { RunContext } from './runner'
import { redactResponseFile } from './responseFiles'

interface Attempt {
  input: SendRequest
  controller: AbortController
  logs: ScriptLog[]
  secrets: string[]
  depth: number
  run?: RunContext
  bodyFile?: string
}
interface PreparedAttempt extends Attempt {
  workspace: Workspace
  state: ScriptInput
  baseline: ScriptInput
  chain: Scripts[]
  allowed: boolean
  approvedFiles: string[]
}
const storedResponse = (response: HttpResponse, cap: number): StoredResponse => ({
  status: response.status, statusText: response.statusText, contentType: response.contentType, headers: response.headers, bodyBytes: response.bodyBytes,
  bodyText: response.bodyText === null ? null : response.bodyText.slice(0, cap), truncated: response.bodyText !== null && response.bodyText.length > cap,
  httpVersion: response.httpVersion, timing: response.timing, tests: response.tests, logs: response.logs, sent: response.sent
})
type TokenResult = { ok: boolean; message: string; expiresInSec?: number }

export class HttpService extends ToolsService implements HttpApi {
  readonly approvalManager: HttpApprovalManager
  private active = new Map<string, AbortController>()
  private bodyFiles = new Map<string, Set<string>>()
  private inFlight = new Set<Promise<unknown>>()
  private lifetime = new AbortController()
  private closing?: Promise<void>
  constructor(deps: HttpServiceDeps) {
    super(deps)
    this.approvalManager = new HttpApprovalManager({ settings: deps.settings, saveSettings: settings => this.saveSettings(settings), mask: text => text })
  }
  approvals(): Promise<HttpApproval[]> { return Promise.resolve(this.approvalManager.list()) }
  answerApproval(id: string, answer: ApprovalAnswer): Promise<void> { return this.approvalManager.answer(id, answer) }
  onApproval(listener: (approvals: HttpApproval[]) => void): () => void { return this.approvalManager.onChange(listener) }
  onHistory(listener: (entry: HistoryEntry) => void): () => void { return this.subscribe('history', listener) }
  async history(project: string | null, filter?: { paneId?: string; text?: string; limit?: number }): Promise<HistoryEntry[]> {
    const machine = await this.storage.machine(project)
    const text = filter?.text?.toLowerCase()
    return machine.history.filter(h => (!filter?.paneId || h.paneId === filter.paneId) && (!text || `${h.url} ${h.method}`.toLowerCase().includes(text))).slice(0, Math.max(0, filter?.limit ?? this.deps.settings().historyLimit))
  }
  async historyResponse(project: string | null, historyId: string): Promise<StoredResponse | null> {
    return await this.storage.readResponse(project, historyId) ?? structuredClone((await this.storage.machine(project)).responses[historyId] ?? null)
  }
  async saveFile(request: SaveFileRequest): Promise<string | null> {
    const name = basename(request.suggestedName).replace(/[\\/:*?"<>|\0]/g, '_').slice(0, 120) || 'download'
    const from = 'bodyFile' in request.source ? request.source.bodyFile : null
    if (from !== null && ![...this.bodyFiles.values()].some(files => files.has(from))) throw new Error('That response file is not available')
    const target = await this.deps.chooseSavePath?.(request.purpose, name)
    if (!target) return null
    if (from !== null) await copyFile(from, target)
    else await writeFile(target, (request.source as { text: string }).text, 'utf8')
    return basename(target)
  }
  async clearHistory(project: string | null): Promise<void> { const machine = await this.storage.machine(project); machine.history = []; machine.responses = {}; machine.runs = []; await this.storage.pruneResponses(project, new Set()); await this.clearResponseFiles(project); await this.storage.saveMachine(project) }
  async cookies(project: string | null): Promise<CookieRow[]> { return (await this.storage.machine(project)).cookies.map(cookie => ({ ...cookie, value: '••••' })) }
  async clearCookies(project: string | null): Promise<void> { (await this.storage.machine(project)).cookies = []; await this.storage.saveMachine(project) }
  async cancel(project: string | null, id: string): Promise<void> { this.active.get(`${this.storage.key(project)}:${id}`)?.abort() }
  send(input: SendRequest): Promise<SendResult> { return this.exchange(input, 0, false) }
  protected sendRun(input: SendRequest, context: RunContext): Promise<SendResult> {
    return this.track(async () => {
      if (!context.keepVariables) context.workspace ??= await this.privateWorkspace(input.projectDir)
      return this.exchange({ ...input, keepResponse: context.saveResponses !== false }, 0, false, undefined, context)
    })
  }
  private track<T>(action: () => Promise<T>): Promise<T> {
    const operation = action()
    this.inFlight.add(operation)
    void operation.then(() => this.inFlight.delete(operation), () => this.inFlight.delete(operation))
    return operation
  }
  private async privateWorkspace(project: string | null): Promise<Workspace> {
    const workspace = await this.storage.load(project)
    if (project !== null) {
      const personal = await this.storage.load(null)
      workspace.globals.push(...personal.globals.filter(v => v.key.startsWith('curl_') && !workspace.globals.some(old => old.key === v.key)))
    }
    return workspace
  }
  private async scriptsAllowed(input: SendRequest, workspace: Workspace, chain: Scripts[]): Promise<boolean> {
    if (!hasScripts(chain)) return true
    const collection = workspace.collections.find(c => c.id === input.collectionId)
    if (!collection) return input.caller.kind === 'user' && !input.collectionId
    const entry = trustEntry(collection)
    const machine = await this.storage.machine(input.projectDir)
    if (machine.trusted.includes(entry)) return true
    if (input.caller.kind === 'user' && await this.deps.trustCollection?.(collection)) {
      machine.trusted = [...machine.trusted.filter(item => item !== collection.id && !item.startsWith(`${collection.id}@`)), entry]
      await this.storage.saveMachine(input.projectDir); return true
    }
    return false
  }
  private exchange(input: SendRequest, depth: number, internal: boolean, parentSignal?: AbortSignal, run?: RunContext): Promise<SendResult> {
    if (this.lifetime.signal.aborted) return Promise.resolve({ ok: false, code: 'cancelled', message: 'HTTP service is closing', logs: [] })
    return this.track(() => this.performExchange(input, depth, internal, parentSignal, run))
  }
  private async performExchange(input: SendRequest, depth: number, internal: boolean, parentSignal?: AbortSignal, run?: RunContext): Promise<SendResult> {
    const key = `${this.storage.key(input.projectDir)}:${input.request.id}`
    const controller = new AbortController()
    const signal = AbortSignal.any([this.lifetime.signal, ...(parentSignal ? [parentSignal] : [])])
    const abort = (): void => controller.abort()
    signal.addEventListener('abort', abort, { once: true })
    if (signal.aborted) controller.abort()
    const attempt: Attempt = { input, controller, logs: [], secrets: [], depth, run }
    let registered = false
    let result: SendResult
    try {
      const detected: Record<string, string> = {}; sanitizeRequest(structuredClone(input.request), detected); attempt.secrets.push(...Object.values(detected))
      if (depth > 8) throw new Error('pm.sendRequest nesting limit exceeded')
      if (this.active.has(key)) result = { ok: false, code: 'bad_request', message: 'This request is already being sent', logs: [] }
      else {
        this.active.set(key, controller); registered = true
        result = await this.executeAttempt(await this.prepareAttempt(attempt))
      }
    } catch (error) {
      result = { ok: false, code: controller.signal.aborted ? 'cancelled' : 'script_error', message: error instanceof Error ? error.message : String(error), logs: attempt.logs }
    }
    try { return await this.finishAttempt(attempt, result, internal) }
    finally { if (registered) this.active.delete(key); signal.removeEventListener('abort', abort) }
  }
  private async prepareAttempt(attempt: Attempt): Promise<PreparedAttempt> {
    const { input } = attempt
    const workspace = structuredClone(attempt.run?.workspace ?? await this.privateWorkspace(input.projectDir))
    attempt.secrets.push(...workspaceSecrets(workspace))
    const detected: Record<string, string> = {}; sanitizeRequest(structuredClone(input.request), detected); attempt.secrets.push(...Object.values(detected))
    const chain = scriptChain(workspace.collections.find(c => c.id === input.collectionId), input.request)
    const allowed = await this.scriptsAllowed(input, workspace, chain)
    if (!allowed && chain.some(script => script.preRequest || script.postResponse)) attempt.logs.push({ level: 'warn', text: 'Collection scripts are not trusted on this machine; scripts skipped.', phase: 'pre' })
    const initial = resolveRequest(input.request, workspace, input.collectionId, input.environmentId, input.variables)
    attempt.secrets.push(...initial.secrets)
    const state = scriptInput(workspace, requestForScripts(input.request, initial.request), input.collectionId, input.environmentId, input.variables ?? {})
    return Object.assign(attempt, { workspace, state, baseline: structuredClone(state), chain, allowed, approvedFiles: requestFiles(initial.request) })
  }
  private async executeAttempt(attempt: PreparedAttempt): Promise<SendResult> {
    await this.runScripts(attempt, 'pre')
    const resolved = resolveRequest(attempt.state.request, attempt.workspace, attempt.input.collectionId, attempt.input.environmentId, attempt.state.variables)
    let request = resolved.request
    if (requestFiles(request).some(path => !attempt.approvedFiles.includes(path))) throw new Error('Scripts cannot introduce filesystem file paths')
    if (request.kind === 'graphql' || request.body.type === 'graphql') request = { ...request, method: 'POST' }
    const detected: Record<string, string> = {}; sanitizeRequest(structuredClone(request), detected); attempt.secrets.push(...Object.values(detected))
    attempt.secrets.push(...resolved.secrets, ...workspaceSecrets(attempt.workspace), ...scriptSecrets(attempt.state))
    attempt.input = { ...attempt.input, request }
    if (attempt.input.caller.kind === 'agent') {
      try { request = await confineRequestFiles(request, attempt.input.projectDir) }
      catch (error) { return { ok: false, code: 'bad_request', message: (error as Error).message, logs: attempt.logs } }
      attempt.input = { ...attempt.input, request }
    }
    const environmentName = attempt.workspace.environments.find(e => e.id === attempt.input.environmentId)?.name ?? 'No environment'
    const authorized = await this.approvalManager.authorize(maskSecrets(attempt.input, attempt.secrets), environmentName, attempt.input.collectionId ? request.name : null, attempt.controller.signal, attempt.input.caller.kind === 'agent' ? approvalRisk(attempt.workspace, attempt.input, request, resolved.usesSecret, [...workspaceSecrets(attempt.workspace), ...scriptSecrets(attempt.state)]) : undefined)
    if (!authorized || attempt.controller.signal.aborted) return { ok: false, code: attempt.controller.signal.aborted ? 'cancelled' : 'denied', message: 'HTTP request denied or cancelled', logs: attempt.logs }
    const authenticated = await this.authorizeOAuth(attempt, request)
    if (!authenticated.ok) return { ok: false, code: attempt.controller.signal.aborted ? 'cancelled' : 'bad_request', message: authenticated.message, logs: attempt.logs }
    return this.deliver(attempt, authenticated.request)
  }
  private async runScripts(attempt: PreparedAttempt, phase: 'pre' | 'post', response?: HttpResponse): Promise<void> {
    if (!attempt.allowed) return
    for (const script of phase === 'pre' ? attempt.chain : [...attempt.chain].reverse()) {
      const source = phase === 'pre' ? script.preRequest : script.postResponse
      if (!source || attempt.controller.signal.aborted) continue
      attempt.state = { ...attempt.state, phase, response }
      const scriptLifetime = new AbortController()
      try {
        const signal = AbortSignal.any([attempt.controller.signal, scriptLifetime.signal])
        const output = await runScript(source, attempt.state, request => this.exchange({ ...attempt.input, request, collectionId: null, variables: attempt.state.variables }, attempt.depth + 1, true, signal, attempt.run), attempt.controller.signal)
        attempt.logs.push(...output.logs)
        if (response) response.tests.push(...output.tests)
        applyScriptOutput(attempt.workspace, output, attempt.input.collectionId, attempt.input.environmentId)
        attempt.state = { ...attempt.state, ...output }
        attempt.secrets.push(...workspaceSecrets(attempt.workspace), ...scriptSecrets(attempt.state))
      } finally { scriptLifetime.abort() }
    }
  }
  private async authorizeOAuth(attempt: PreparedAttempt, request: HttpRequest): Promise<{ ok: true; request: HttpRequest } | { ok: false; message: string }> {
    if (request.auth.type !== 'oauth2') return { ok: true, request }
    const { input, workspace } = attempt
    const token = request.auth.tokenVariable
    let variables = [...(workspace.environments.find(e => e.id === input.environmentId)?.variables ?? []), ...workspace.globals]
    const expiry = Number(variables.find(v => v.key === `${token}_expires_at`)?.currentValue ?? 0)
    if (!variables.find(v => v.key === token)?.currentValue || expiry && expiry < Date.now()) {
      const fetched = await this.oauthToken(input.projectDir, input.collectionId, input.request, input.environmentId, input.caller, attempt.controller.signal)
      if (!fetched.ok) return { ok: false, message: fetched.message }
      const fresh = await this.privateWorkspace(input.projectDir)
      workspace.environments = fresh.environments; workspace.globals = fresh.globals
      mergeScriptScopes(workspace, attempt.baseline, attempt.state, input.collectionId, input.environmentId)
      const refreshed = scriptInput(workspace, attempt.state.request, input.collectionId, input.environmentId, attempt.state.variables)
      attempt.state = { ...attempt.state, ...refreshed, iterationData: attempt.state.iterationData }
      variables = [...(workspace.environments.find(e => e.id === input.environmentId)?.variables ?? []), ...workspace.globals]
    }
    const access = variables.find(v => v.key === token)?.currentValue ?? ''
    attempt.secrets.push(access)
    return { ok: true, request: { ...request, auth: { type: 'bearer', token: access } } }
  }
  private async deliver(attempt: PreparedAttempt, request: HttpRequest): Promise<SendResult> {
    const machine = await this.storage.machine(attempt.input.projectDir)
    attempt.secrets.push(...machine.cookies.map(cookie => cookie.value))
    const result = await sendHttp(request, { signal: attempt.controller.signal, projectDir: attempt.input.projectDir, cookies: machine.cookies, bodyCapBytes: this.deps.settings().bodyCapBytes })
    if (result.ok) {
      if (result.response.bodyFile) { attempt.bodyFile = result.response.bodyFile; this.rememberResponseFile(attempt.input.projectDir, attempt.bodyFile) }
      if (request.settings.useCookieJar !== false) machine.cookies = result.response.cookies
      attempt.secrets.push(...machine.cookies.map(cookie => cookie.value))
      for (const header of result.response.headers) if (header.key.toLowerCase() === 'set-cookie') {
        const value = /^[^=]+=([^;]*)/.exec(header.value)?.[1]; if (value) attempt.secrets.push(value)
      }
      await this.runScripts(attempt, 'post', result.response)
      if (attempt.bodyFile) await redactResponseFile(attempt.bodyFile, attempt.secrets)
      result.response.logs.push(...attempt.logs)
    } else result.logs.push(...attempt.logs)
    await this.persistScripts(attempt)
    return result
  }
  private async persistScripts(attempt: PreparedAttempt): Promise<void> {
    if (attempt.run && !attempt.run.keepVariables) { attempt.run.workspace = attempt.workspace; return }
    if (!attempt.allowed || !hasScopeChanges(attempt.baseline, attempt.state)) return
    await this.mutate(attempt.input.projectDir, current => mergeScriptScopes(current, attempt.baseline, attempt.state, attempt.input.collectionId, attempt.input.environmentId))
  }
  private async finishAttempt(attempt: Attempt, result: SendResult, internal: boolean): Promise<SendResult> {
    if (!result.ok && attempt.bodyFile) {
      await rm(attempt.bodyFile, { force: true })
      this.bodyFiles.get(this.storage.key(attempt.input.projectDir))?.delete(attempt.bodyFile)
    }
    const masked = maskSecrets(result, attempt.secrets)
    await this.record(maskSecrets(attempt.input, attempt.secrets), masked, attempt.run?.runId)
    return internal && result.ok ? result : masked
  }
  private async record(input: SendRequest, result: SendResult, runId?: string): Promise<void> {
    const workspace = await this.privateWorkspace(input.projectDir)
    const machine = await this.storage.machine(input.projectDir)
    const entry: HistoryEntry = maskSecrets({ id: randomUUID(), at: Date.now(), method: input.request.method, url: result.ok ? result.response.sent.url : input.request.url, status: result.ok ? result.response.status : null, totalMs: result.ok ? result.response.timing.totalMs : null, bodyBytes: result.ok ? result.response.bodyBytes : null, caller: input.caller, paneId: input.caller.paneId ?? null, requestId: input.request.id, collectionId: input.collectionId, ...(runId ? { runId } : {}) }, workspaceSecrets(workspace))
    machine.history.unshift(entry); machine.history.length = Math.min(machine.history.length, this.deps.settings().historyLimit)
    machine.responses = {}
    if (result.ok && input.keepResponse !== false) await this.storage.saveResponse(input.projectDir, entry.id, storedResponse(result.response, Math.min(STORED_BODY_CAP, this.deps.settings().bodyCapBytes)))
    await this.storage.pruneResponses(input.projectDir, new Set(machine.history.map(h => h.id)))
    await this.storage.saveMachine(input.projectDir); this.events.emit('history', entry)
  }
  fetchOAuthToken(project: string | null, collectionId: string | null, request: HttpRequest, environmentId: string | null): Promise<TokenResult> {
    if (this.lifetime.signal.aborted) return Promise.resolve({ ok: false, message: 'HTTP service is closing' })
    return this.track(() => this.oauthToken(project, collectionId, request, environmentId, { kind: 'user' }, this.lifetime.signal))
  }
  private async oauthToken(project: string | null, collectionId: string | null, request: HttpRequest, environmentId: string | null, caller: SendRequest['caller'], signal?: AbortSignal): Promise<TokenResult> {
    const workspace = await this.privateWorkspace(project)
    const { request: resolved, secrets } = resolveRequest(request, workspace, collectionId, environmentId)
    if (resolved.auth.type !== 'oauth2') return { ok: false, message: 'Request does not use OAuth 2.0' }
    const auth = resolved.auth
    try {
      const variables = [...(workspace.environments.find(e => e.id === environmentId)?.variables ?? []), ...workspace.globals]
      const fields = oauthFields(auth, variables)
      secrets.push(...Object.values(fields))
      const tokenRequest = newRequest('OAuth token', auth.tokenUrl)
      tokenRequest.method = 'POST'; tokenRequest.settings = request.settings
      tokenRequest.body = { type: 'urlencoded', fields: Object.entries(fields).map(([key, value]) => ({ key, value, enabled: true })) }
      const result = await this.exchange({ projectDir: project, request: tokenRequest, collectionId: null, environmentId, caller }, 1, true, signal)
      if (!result.ok) return { ok: false, message: maskSecrets(result.message, secrets) }
      const token: unknown = JSON.parse(result.response.bodyText ?? '{}')
      if (signal?.aborted) return { ok: false, message: 'OAuth token request cancelled' }
      if (result.response.status >= 400 || !validOAuthToken(token)) return { ok: false, message: 'OAuth provider returned invalid token fields' }
      await this.mutate(project, current => saveOAuthToken(current, environmentId, auth, token))
      return { ok: true, message: 'Access token stored securely', expiresInSec: token.expires_in }
    } catch (error) { return { ok: false, message: maskSecrets(error instanceof SyntaxError ? 'OAuth provider returned invalid JSON' : (error as Error).message, secrets) } }
  }
  private rememberResponseFile(project: string | null, file: string): void {
    const key = this.storage.key(project)
    const files = this.bodyFiles.get(key) ?? new Set<string>()
    files.add(file); this.bodyFiles.set(key, files)
  }
  private async clearResponseFiles(project?: string | null): Promise<void> {
    const keys = project === undefined ? [...this.bodyFiles.keys()] : [this.storage.key(project)]
    for (const key of keys) { await Promise.all([...(this.bodyFiles.get(key) ?? [])].map(file => rm(file, { force: true }))); this.bodyFiles.delete(key) }
  }
  override close(): Promise<void> {
    this.closing ??= this.shutdown()
    return this.closing
  }
  private async shutdown(): Promise<void> {
    this.runner.close(); this.lifetime.abort()
    for (const controller of this.active.values()) controller.abort()
    this.approvalManager.dispose()
    while (this.inFlight.size) await Promise.allSettled([...this.inFlight])
    await super.close()
    await this.clearResponseFiles()
  }
}
