import { randomUUID } from 'node:crypto'
import type { HttpApi } from '../../shared/http/api'
import type { ApprovalAnswer, CookieRow, HistoryEntry, HttpApproval, HttpRequest, HttpResponse, ScriptLog, SendRequest, SendResult, Workspace } from '../../shared/http/types'
import { maskSecrets, resolveRequest } from '../../shared/http/variables'
import { newRequest } from '../../shared/http/formatHelpers'
import { sanitizeRequest } from '../../shared/http/formatHelpers'
import { HttpApprovalManager } from './approval'
import { runScript } from './scripts'
import { sendHttp } from './transport'
import { secretName, workspaceSecrets } from './secrets'
import { scriptChain, scriptInput, applyScriptOutput } from './exchange'
import { ToolsService } from './tools'
import type { HttpServiceDeps } from './workspace'
import type { RunContext } from './runner'
import { rm } from 'node:fs/promises'
import { redactResponseFile } from './responseFiles'

export class HttpService extends ToolsService implements HttpApi {
  readonly approvalManager: HttpApprovalManager
  private active = new Map<string, AbortController>()
  private bodyFiles = new Map<string, Set<string>>()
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
  async clearHistory(project: string | null): Promise<void> { (await this.storage.machine(project)).history = []; await this.clearResponseFiles(project); await this.storage.saveMachine(project) }
  async cookies(project: string | null): Promise<CookieRow[]> {
    return (await this.storage.machine(project)).cookies.map(cookie => ({ ...cookie, value: '••••' }))
  }
  async clearCookies(project: string | null): Promise<void> { (await this.storage.machine(project)).cookies = []; await this.storage.saveMachine(project) }
  async cancel(project: string | null, id: string): Promise<void> { this.active.get(`${this.storage.key(project)}:${id}`)?.abort() }
  send(input: SendRequest): Promise<SendResult> { return this.exchange(input, 0, false) }
  protected async sendRun(input: SendRequest, context: RunContext): Promise<SendResult> {
    if (!context.keepVariables) context.workspace ??= await this.privateWorkspace(input.projectDir)
    return this.exchange(input, 0, false, undefined, context)
  }

  private async privateWorkspace(project: string | null): Promise<Workspace> {
    const workspace = await this.storage.load(project)
    if (project !== null) {
      const personal = await this.storage.load(null)
      // Curl secrets are deliberately machine-only; do not merge ordinary personal variables.
      workspace.globals.push(...personal.globals.filter(v => v.key.startsWith('curl_') && !workspace.globals.some(old => old.key === v.key)))
    }
    return workspace
  }
  private async scriptsAllowed(input: SendRequest, workspace: Workspace): Promise<boolean> {
    if (!input.collectionId) return true
    const machine = await this.storage.machine(input.projectDir)
    if (!machine.untrusted.includes(input.collectionId) || machine.trusted.includes(input.collectionId)) return true
    const collection = workspace.collections.find(c => c.id === input.collectionId)
    if (collection && input.caller.kind === 'user' && await this.deps.trustCollection?.(collection)) {
      machine.trusted.push(input.collectionId); await this.storage.saveMachine(input.projectDir); return true
    }
    return false
  }
  private async exchange(input: SendRequest, depth: number, internal: boolean, parentSignal?: AbortSignal, run?: RunContext): Promise<SendResult> {
    if (depth > 8) return { ok: false, code: 'script_error', message: 'pm.sendRequest nesting limit exceeded', logs: [] }
    const logs: ScriptLog[] = []; let secrets: string[] = []
    const key = `${this.storage.key(input.projectDir)}:${input.request.id}`
    const controller = new AbortController()
    const abort = (): void => controller.abort()
    parentSignal?.addEventListener('abort', abort, { once: true })
    if (parentSignal?.aborted) controller.abort()
    if (this.active.has(key)) return { ok: false, code: 'bad_request', message: 'This request is already being sent', logs }
    this.active.set(key, controller)
    try {
      const workspace = structuredClone(run?.workspace ?? await this.privateWorkspace(input.projectDir))
      secrets = workspaceSecrets(workspace)
      const detected: Record<string, string> = {}; sanitizeRequest(structuredClone(input.request), detected); secrets.push(...Object.values(detected))
      const collection = workspace.collections.find(c => c.id === input.collectionId)
      const chain = scriptChain(collection, input.request)
      const allowed = await this.scriptsAllowed(input, workspace)
      if (!allowed && chain.some(s => s.preRequest || s.postResponse)) logs.push({ level: 'warn', text: 'Collection scripts are not trusted on this machine; scripts skipped.', phase: 'pre' })
      const initial = resolveRequest(input.request, workspace, input.collectionId, input.environmentId, input.variables)
      secrets.push(...initial.secrets)
      const filePaths = (request: HttpRequest): string[] => request.body.type === 'binary' ? [request.body.file] : request.body.type === 'form' ? request.body.fields.filter(f => f.enabled && f.type === 'file').map(f => f.value) : []
      const approvedFiles = filePaths(initial.request)
      const scriptRequest = structuredClone(input.request)
      if (scriptRequest.body.type === 'binary' && initial.request.body.type === 'binary') scriptRequest.body.file = initial.request.body.file
      if (scriptRequest.body.type === 'form' && initial.request.body.type === 'form') {
        const initialFields = initial.request.body.fields
        scriptRequest.body.fields = scriptRequest.body.fields.map((field, i) => field.type === 'file' ? { ...field, value: initialFields[i].value } : field)
      }
      let state = scriptInput(workspace, scriptRequest, input.collectionId, input.environmentId, input.variables ?? {})
      const scripts = async (phase: 'pre' | 'post', response?: HttpResponse): Promise<void> => {
        if (!allowed) return
        for (const script of phase === 'pre' ? chain : [...chain].reverse()) {
          const source = phase === 'pre' ? script.preRequest : script.postResponse
          if (!source || controller.signal.aborted) continue
          state = { ...state, phase, response }
          const scriptLifetime = new AbortController()
          let output
          try {
            output = await runScript(source, state, request => this.exchange({ ...input, request, collectionId: null, variables: state.variables }, depth + 1, true, AbortSignal.any([controller.signal, scriptLifetime.signal]), run), controller.signal)
          } finally { scriptLifetime.abort() }
          logs.push(...output.logs)
          if (response) response.tests.push(...output.tests)
          applyScriptOutput(workspace, output, input.collectionId, input.environmentId)
          state = { ...state, ...output }
        }
      }
      await scripts('pre')
      let resolved = resolveRequest(state.request, workspace, input.collectionId, input.environmentId, state.variables)
      if (filePaths(resolved.request).some(path => !approvedFiles.includes(path))) throw new Error('Scripts cannot introduce filesystem file paths')
      if (resolved.request.kind === 'graphql' || resolved.request.body.type === 'graphql') resolved.request.method = 'POST'
      secrets = [...secrets, ...resolved.secrets, ...workspaceSecrets(workspace)]
      const preview = maskSecrets({ ...input, request: resolved.request }, secrets)
      const environmentName = workspace.environments.find(e => e.id === input.environmentId)?.name ?? 'No environment'
      if (!await this.approvalManager.authorize(preview, environmentName, input.collectionId ? input.request.name : null, controller.signal)) return { ok: false, code: controller.signal.aborted ? 'cancelled' : 'denied', message: 'HTTP request denied or cancelled', logs: maskSecrets(logs, secrets) }
      if (controller.signal.aborted) return { ok: false, code: 'cancelled', message: 'Request cancelled', logs: maskSecrets(logs, secrets) }
      if (resolved.request.auth.type === 'oauth2') {
        const token = resolved.request.auth.tokenVariable
        const variables = [...(workspace.environments.find(e => e.id === input.environmentId)?.variables ?? []), ...workspace.globals]
        const expiry = Number(variables.find(v => v.key === `${token}_expires_at`)?.currentValue ?? 0)
        if (!variables.find(v => v.key === token)?.currentValue || expiry && expiry < Date.now()) {
          const fetched = await this.oauthToken(input.projectDir, input.collectionId, input.request, input.environmentId, input.caller, controller.signal)
          if (!fetched.ok) return maskSecrets({ ok: false, code: controller.signal.aborted ? 'cancelled' : 'bad_request', message: fetched.message, logs }, secrets)
          const fresh = await this.privateWorkspace(input.projectDir)
          workspace.environments = fresh.environments; workspace.globals = fresh.globals
        }
        const access = [...(workspace.environments.find(e => e.id === input.environmentId)?.variables ?? []), ...workspace.globals].find(v => v.key === token)?.currentValue ?? ''
        resolved = { ...resolved, request: { ...resolved.request, auth: { type: 'bearer', token: access } } }; secrets.push(access)
      }
      const machine = await this.storage.machine(input.projectDir)
      secrets.push(...machine.cookies.map(cookie => cookie.value))
      const result = await sendHttp(resolved.request, { signal: controller.signal, projectDir: input.projectDir, cookies: machine.cookies, bodyCapBytes: this.deps.settings().bodyCapBytes })
      if (result.ok) {
        machine.cookies = result.response.cookies
        secrets.push(...machine.cookies.map(cookie => cookie.value))
        for (const header of result.response.headers) if (header.key.toLowerCase() === 'set-cookie') {
          const value = /^[^=]+=([^;]*)/.exec(header.value)?.[1]; if (value) secrets.push(value)
        }
        await scripts('post', result.response)
        secrets.push(...workspaceSecrets(workspace))
        for (const values of [state.variables, state.collection, state.environment, state.globals]) for (const [name, value] of Object.entries(values)) if (secretName(name)) secrets.push(value)
        if (result.response.bodyFile) {
          const file = result.response.bodyFile
          const key = this.storage.key(input.projectDir); const files = this.bodyFiles.get(key) ?? new Set<string>(); files.add(file); this.bodyFiles.set(key, files)
          await redactResponseFile(file, secrets)
        }
        result.response.logs.push(...logs)
      } else result.logs.push(...logs)
      // Persist only the changed script scopes, preserving concurrent edits elsewhere.
      if (run && !run.keepVariables) run.workspace = workspace
      else if (allowed && chain.some(s => s.preRequest || s.postResponse)) await this.mutate(input.projectDir, current => {
        current.globals = workspace.globals.filter(v => !v.key.startsWith('curl_'))
        const env = workspace.environments.find(e => e.id === input.environmentId)
        if (env) { const target = current.environments.find(e => e.id === env.id); if (target) target.variables = env.variables }
        const c = current.collections.find(c => c.id === input.collectionId); if (c && collection) c.variables = collection.variables
      })
      const masked = maskSecrets(result, secrets)
      await this.record(maskSecrets(input, secrets), masked)
      return internal ? result : masked
    } catch (error) {
      const result: SendResult = { ok: false, code: controller.signal.aborted ? 'cancelled' : 'script_error', message: (error as Error).message, logs }
      const masked = maskSecrets(result, secrets); await this.record(maskSecrets(input, secrets), masked).catch(() => undefined); return masked
    } finally { this.active.delete(key); parentSignal?.removeEventListener('abort', abort) }
  }

  private async record(input: SendRequest, result: SendResult): Promise<void> {
    const workspace = await this.privateWorkspace(input.projectDir)
    const machine = await this.storage.machine(input.projectDir)
    const entry: HistoryEntry = maskSecrets({ id: randomUUID(), at: Date.now(), method: input.request.method, url: result.ok ? result.response.sent.url : input.request.url, status: result.ok ? result.response.status : null, totalMs: result.ok ? result.response.timing.totalMs : null, caller: input.caller, paneId: input.caller.kind === 'agent' ? input.caller.paneId : null, requestId: input.request.id, collectionId: input.collectionId }, workspaceSecrets(workspace))
    machine.history.unshift(entry); machine.history.length = Math.min(machine.history.length, this.deps.settings().historyLimit)
    await this.storage.saveMachine(input.projectDir); this.events.emit('history', entry)
  }

  async fetchOAuthToken(project: string | null, collectionId: string | null, request: HttpRequest, environmentId: string | null): Promise<{ ok: boolean; message: string; expiresInSec?: number }> {
    return this.oauthToken(project, collectionId, request, environmentId, { kind: 'user' })
  }
  private async oauthToken(project: string | null, collectionId: string | null, request: HttpRequest, environmentId: string | null, caller: SendRequest['caller'], signal?: AbortSignal): Promise<{ ok: boolean; message: string; expiresInSec?: number }> {
    const workspace = await this.privateWorkspace(project)
    const { request: resolved, secrets } = resolveRequest(request, workspace, collectionId, environmentId)
    if (resolved.auth.type !== 'oauth2') return { ok: false, message: 'Request does not use OAuth 2.0' }
    const auth = resolved.auth
    const variables = [...(workspace.environments.find(e => e.id === environmentId)?.variables ?? []), ...workspace.globals]
    const get = (key: string): string => variables.find(v => v.key === key)?.currentValue ?? ''
    const refresh = get(`${auth.tokenVariable}_refresh_token`)
    const fields: Record<string, string> = { grant_type: refresh ? 'refresh_token' : auth.grant, client_id: auth.clientId, client_secret: auth.clientSecret ?? '' }
    if (refresh) fields.refresh_token = refresh
    else if (auth.grant === 'password') { fields.username = auth.username ?? ''; fields.password = auth.password ?? '' }
    else if (auth.grant === 'authorization_code') { fields.code = get('oauth_code'); fields.redirect_uri = get('oauth_redirect_uri'); if (!fields.code) return { ok: false, message: 'Set oauth_code and oauth_redirect_uri variables after authorizing at the provider auth URL' } }
    else if (auth.grant === 'refresh_token') return { ok: false, message: `Set the secret variable ${auth.tokenVariable}_refresh_token first` }
    if (auth.scope) fields.scope = auth.scope
    const tokenRequest = newRequest('OAuth token', auth.tokenUrl)
    tokenRequest.method = 'POST'; tokenRequest.auth = { type: 'none' }; tokenRequest.settings = request.settings
    tokenRequest.body = { type: 'urlencoded', fields: Object.entries(fields).map(([key, value]) => ({ key, value, enabled: true })) }
    const result = await this.exchange({ projectDir: project, request: tokenRequest, collectionId: null, environmentId, caller }, 1, true, signal)
    if (!result.ok) return { ok: false, message: maskSecrets(result.message, [...secrets, ...Object.values(fields)]) }
    try {
      const token = JSON.parse(result.response.bodyText ?? '{}') as { access_token?: string; refresh_token?: string; expires_in?: number; error_description?: string }
      if (signal?.aborted) return { ok: false, message: 'OAuth token request cancelled' }
      if (result.response.status >= 400 || !token.access_token) return { ok: false, message: 'OAuth provider did not return an access token' }
      await this.mutate(project, current => {
        const env = current.environments.find(e => e.id === environmentId)
        const rows = env?.variables ?? current.globals
        const save = (key: string, value: string, secret = true): void => {
          const previous = rows.find(v => v.key === key)
          if (previous) { previous.currentValue = value; previous.type = secret ? 'secret' : 'default'; previous.sharedValue = '' }
          else rows.push({ key, type: secret ? 'secret' : 'default', sharedValue: '', currentValue: value, enabled: true })
        }
        save(auth.tokenVariable, token.access_token!)
        if (token.refresh_token) save(`${auth.tokenVariable}_refresh_token`, token.refresh_token)
        if (token.expires_in) save(`${auth.tokenVariable}_expires_at`, String(Date.now() + token.expires_in * 1000 - 30000), false)
      })
      return { ok: true, message: 'Access token stored securely', expiresInSec: token.expires_in }
    } catch { return { ok: false, message: 'OAuth provider returned invalid JSON' } }
  }
  private async clearResponseFiles(project?: string | null): Promise<void> {
    const keys = project === undefined ? [...this.bodyFiles.keys()] : [this.storage.key(project)]
    for (const key of keys) { await Promise.all([...(this.bodyFiles.get(key) ?? [])].map(file => rm(file, { force: true }))); this.bodyFiles.delete(key) }
  }
  override async close(): Promise<void> { for (const controller of this.active.values()) controller.abort(); this.approvalManager.dispose(); await super.close(); await this.clearResponseFiles() }
}
