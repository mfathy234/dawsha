import { randomUUID } from 'node:crypto'
import { readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import WebSocket from 'ws'
import type { ImportResult, WsEvent } from '../../shared/http/api'
import type { Caller, CodeLanguage, HttpRequest, ImportFormat, MockHit, MockServer, RunConfig, RunProgress, RunRecord, SendRequest, SendResult } from '../../shared/http/types'
import { parseCurl as curl } from '../../shared/http/curl'
import { exportPostman, importText } from '../../shared/http/import'
import { generateSnippet } from '../../shared/http/snippets'
import { maskSecrets, resolveRequest } from '../../shared/http/variables'
import { atomicJson, assertSafePath } from './files'
import { MockServers } from './mocks'
import { HttpRunner, type RunContext } from './runner'
import { workspaceSecrets } from './secrets'
import { WorkspaceService, type HttpServiceDeps } from './workspace'
import { sanitizeRequest } from '../../shared/http/formatHelpers'
import { applyAuth } from './auth'
import { cookiesFor } from './cookies'

const MAX_RUNS = 50

export abstract class ToolsService extends WorkspaceService {
  protected readonly runner: HttpRunner
  protected readonly mockServers: MockServers
  private sockets = new Map<string, { socket: WebSocket; secrets: string[] }>()
  constructor(deps: HttpServiceDeps) {
    super(deps)
    this.runner = new HttpRunner((project, id) => this.getCollection(project, id), (input, context) => this.sendRun(input, context), event => this.events.emit('run', event), (project, id) => this.cancel(project, id))
    this.runner.onFinished = (config, record) => this.keepRun(config, record)
    this.mockServers = new MockServers((project, id) => this.getCollection(project, id), (id, hit) => this.events.emit('mock', id, hit))
  }
  abstract send(input: SendRequest): Promise<SendResult>
  protected abstract sendRun(input: SendRequest, context: RunContext): Promise<SendResult>
  abstract cancel(project: string | null, id: string): Promise<void>

  async parseCurl(text: string): Promise<{ ok: true; request: HttpRequest; movedToken: boolean } | { ok: false; error: string }> {
    try {
      const parsed = curl(text)
      // parseCurl has no project argument: bind extracted credentials to personal
      // machine globals, which are available when the pasted request is sent.
      const secrets: Record<string, string> = {}
      let serialized = JSON.stringify(parsed.request)
      for (const [key, value] of Object.entries(parsed.secrets)) {
        const unique = `curl_${randomUUID().replace(/-/g, '')}_${key}`
        serialized = serialized.split(`{{${key}}}`).join(`{{${unique}}}`); secrets[unique] = value
      }
      parsed.request = JSON.parse(serialized) as HttpRequest
      await this.installSecrets(null, secrets)
      return { ok: true, request: parsed.request, movedToken: parsed.movedToken }
    } catch (error) { return { ok: false, error: (error as Error).message } }
  }
  protected async installSecrets(project: string | null, secrets: Record<string, string>): Promise<void> {
    if (!Object.keys(secrets).length) return
    await this.mutate(project, workspace => {
      for (const [key, value] of Object.entries(secrets)) {
        let found = false
        for (const variable of [...workspace.globals, ...workspace.environments.flatMap(e => e.variables)]) {
          if (variable.key === key && variable.type === 'secret') { variable.currentValue = value; found = true }
        }
        if (!found) workspace.globals.push({ key, type: 'secret', currentValue: value, sharedValue: '', enabled: true })
      }
    })
  }
  async snippet(project: string | null, request: HttpRequest, environmentId: string | null, language: CodeLanguage, includeSecrets: boolean): Promise<string> {
    const resolved = await this.resolveTool(project, request, environmentId)
    const result = generateSnippet(resolved.request, language)
    return includeSecrets ? result : maskSecrets(result, resolved.secrets)
  }
  private async resolveTool(project: string | null, request: HttpRequest, environmentId: string | null): Promise<{ request: HttpRequest; secrets: string[] }> {
    const workspace = await this.storage.load(project)
    if (project !== null) {
      const personal = await this.storage.load(null)
      workspace.globals.push(...personal.globals.filter(v => v.key.startsWith('curl_') && !workspace.globals.some(old => old.key === v.key)))
    }
    const collection = workspace.collections.find(c => !!c.requests[request.id])
    const result = resolveRequest(request, workspace, collection?.id ?? null, environmentId)
    const detected: Record<string, string> = {}; sanitizeRequest(structuredClone(result.request), detected)
    result.secrets.push(...Object.values(detected)); return result
  }
  async importFrom(project: string | null, format: ImportFormat, source: { text: string } | { file: string }): Promise<ImportResult> {
    let text: string
    if ('text' in source) text = source.text
    else {
      await assertSafePath(source.file)
      if (format === 'bruno' && !(source.file.endsWith('.bru'))) text = await this.readBruno(source.file)
      else text = await readFile(source.file, 'utf8')
    }
    const imported = importText(format, text)
    const prefix = `import_${randomUUID().replace(/-/g, '')}_`
    for (const variable of imported.globals ?? []) {
      if (variable.type !== 'secret') continue
      const original = variable.key; const unique = `${prefix}${original}`
      variable.currentValue ||= imported.secrets[original] ?? ''
      variable.key = unique
      for (let index = 0; index < imported.collections.length; index++) {
        imported.collections[index] = JSON.parse(JSON.stringify(imported.collections[index]).split(`{{${original}}}`).join(`{{${unique}}}`))
      }
    }
    for (const collection of imported.collections) collection.id = randomUUID()
    for (const environment of imported.environments) environment.id = randomUUID()
    // Trust metadata must exist before the imported project files become visible.
    const machine = await this.storage.machine(project)
    machine.untrusted.push(...imported.collections.map(c => c.id)); await this.storage.saveMachine(project)
    await this.mutate(project, workspace => {
      workspace.collections.push(...imported.collections)
      workspace.environments.push(...imported.environments)
      workspace.globals.push(...(imported.globals ?? []).filter(v => !workspace.globals.some(old => old.key === v.key)))
    })
    return { collections: imported.collections.length, requests: imported.collections.reduce((sum, c) => sum + Object.keys(c.requests).length, 0), environments: imported.environments.length, secretsMoved: Object.keys(imported.secrets), warnings: imported.warnings }
  }
  private async readBruno(dir: string): Promise<string> {
    const parts: string[] = []
    await assertSafePath(dir)
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      if (entry.isSymbolicLink()) throw new Error('Bruno import cannot follow symbolic links')
      if (entry.isDirectory()) parts.push(await this.readBruno(join(dir, entry.name)))
      else if (entry.name.endsWith('.bru')) parts.push(await readFile(join(dir, entry.name), 'utf8'))
    }
    return parts.join('\n###\n')
  }
  async exportCollection(project: string | null, collectionId: string, file: string): Promise<void> {
    const workspace = await this.storage.load(project)
    await atomicJson(file, exportPostman(maskSecrets(this.findCollection(workspace, collectionId), workspaceSecrets(workspace))))
  }
  private async keepRun(config: RunConfig, record: RunRecord): Promise<void> {
    const workspace = await this.storage.load(config.projectDir)
    const machine = await this.storage.machine(config.projectDir)
    const environmentName = workspace.environments.find(entry => entry.id === config.environmentId)?.name ?? null
    machine.runs = [maskSecrets({ ...record, environmentName }, workspaceSecrets(workspace)), ...machine.runs].slice(0, MAX_RUNS)
    await this.storage.saveMachine(config.projectDir)
  }
  async listRuns(project: string | null): Promise<RunRecord[]> { return structuredClone((await this.storage.machine(project)).runs) }
  async getRun(project: string | null, runId: string): Promise<RunRecord | null> { return structuredClone((await this.storage.machine(project)).runs.find(run => run.runId === runId) ?? null) }
  async startRun(config: RunConfig): Promise<string> { return this.runner.start(config) }
  async startAgentRun(config: RunConfig, caller: Caller): Promise<string> { return this.runner.start(config, caller) }
  async stopRun(id: string): Promise<void> { this.runner.stop(id) }
  onRunProgress(listener: (progress: RunProgress) => void): () => void { return this.subscribe('run', listener) }
  async mockLog(_project: string | null, id: string): Promise<MockHit[]> { return this.mockServers.log(id) }
  onMockHit(listener: (mockId: string, hit: MockHit) => void): () => void { return this.subscribe('mock', listener) }
  async mocks(project: string | null): Promise<MockServer[]> { return (await this.storage.machine(project)).mocks.map(mock => ({ ...mock, running: this.mockServers.isRunning(mock.id) })) }
  async saveMock(project: string | null, mock: MockServer): Promise<MockServer> {
    await this.getCollection(project, mock.collectionId)
    if (!mock.id || !Number.isInteger(mock.port) || mock.port < 0 || mock.port > 65535 || mock.delayMs < 0 || mock.delayMs > 3600000) throw new Error('Invalid mock configuration')
    const machine = await this.storage.machine(project)
    const next = { ...mock, running: this.mockServers.isRunning(mock.id) }; const index = machine.mocks.findIndex(m => m.id === mock.id)
    if (index < 0) machine.mocks.push(next); else machine.mocks[index] = next
    await this.storage.saveMachine(project); return next
  }
  async startMock(project: string | null, id: string): Promise<MockServer> {
    const machine = await this.storage.machine(project); const mock = machine.mocks.find(m => m.id === id)
    if (!mock) throw new Error('Mock server not found')
    const started = await this.mockServers.start(mock, project); Object.assign(mock, started); await this.storage.saveMachine(project); return started
  }
  async deleteMock(project: string | null, id: string): Promise<void> {
    await this.mockServers.stop(id)
    this.mockServers.forget(id)
    const machine = await this.storage.machine(project)
    machine.mocks = machine.mocks.filter(m => m.id !== id); await this.storage.saveMachine(project)
  }
  async stopMock(_project: string | null, id: string): Promise<void> { await this.mockServers.stop(id) }
  onWsEvent(listener: (event: WsEvent) => void): () => void { return this.subscribe('ws', listener) }
  async wsConnect(project: string | null, request: HttpRequest, environmentId: string | null): Promise<string> {
    const resolved = await this.resolveTool(project, request, environmentId)
    const url = new URL(resolved.request.url)
    if (!['ws:', 'wss:'].includes(url.protocol)) throw new Error('WebSocket URL must use ws or wss')
    for (const row of resolved.request.params.filter(row => row.enabled)) url.searchParams.append(row.key, row.value)
    const id = randomUUID()
    const headers = Object.fromEntries(resolved.request.headers.filter(h => h.enabled).map(h => [h.key.toLowerCase(), h.value]))
    if (resolved.request.settings.useSystemProxy) throw new Error('System proxy support is not available for WebSocket connections')
    if (resolved.request.auth.type === 'digest') throw new Error('Digest WebSocket authorization is not supported yet')
    if (resolved.request.auth.type === 'oauth2') {
      const token = await this.revealSecret(project, environmentId ?? 'globals', resolved.request.auth.tokenVariable) || await this.revealSecret(project, 'globals', resolved.request.auth.tokenVariable)
      if (!token) throw new Error('Fetch an OAuth access token before connecting the WebSocket')
      headers.authorization = `Bearer ${token}`; resolved.secrets.push(token)
    } else applyAuth(resolved.request.auth, url, headers, 'GET', Buffer.alloc(0))
    if (resolved.request.settings.useCookieJar !== false && !headers.cookie) {
      const jar = (await this.storage.machine(project)).cookies
      const cookieUrl = new URL(url); cookieUrl.protocol = url.protocol === 'wss:' ? 'https:' : 'http:'
      const value = cookiesFor(cookieUrl, jar); if (value) headers.cookie = value
      resolved.secrets.push(...jar.map(cookie => cookie.value))
    }
    const verify = resolved.request.settings.verifySsl ?? 'auto'
    const socket = new WebSocket(url, { headers, rejectUnauthorized: verify === 'on' || verify === 'auto' && !['localhost', '127.0.0.1', '[::1]'].includes(url.hostname), handshakeTimeout: resolved.request.settings.timeoutMs ?? 30000, maxPayload: this.deps.settings().bodyCapBytes })
    this.sockets.set(id, { socket, secrets: resolved.secrets })
    const emit = (kind: WsEvent['kind'], text: string): void => { this.events.emit('ws', { connectionId: id, kind, at: Date.now(), text: maskSecrets(text, resolved.secrets) }) }
    socket.on('open', () => emit('open', 'Connected'))
    socket.on('message', data => emit('message-in', data.toString()))
    socket.on('error', error => emit('error', error.message))
    socket.on('close', (code, reason) => { this.sockets.delete(id); emit('close', `${code} ${reason.toString()}`) })
    return id
  }
  async wsSend(id: string, text: string): Promise<void> {
    const item = this.sockets.get(id); if (!item || item.socket.readyState !== WebSocket.OPEN) throw new Error('WebSocket is not connected')
    item.socket.send(text); this.events.emit('ws', { connectionId: id, kind: 'message-out', at: Date.now(), text: maskSecrets(text, item.secrets) })
  }
  async wsClose(id: string): Promise<void> { this.sockets.get(id)?.socket.close() }
  async close(): Promise<void> { this.runner.close(); for (const { socket } of this.sockets.values()) socket.terminate(); this.sockets.clear(); await this.mockServers.close(); this.storage.close(); this.events.removeAllListeners() }
}
