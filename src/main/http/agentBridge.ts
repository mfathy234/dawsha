import { randomUUID } from 'node:crypto'
import { RateLimiter } from '../../shared/agentControlRate'
import type { AgentCaller, CliReply, CliRequest } from '../../shared/cli'
import { parseCurl } from '../../shared/http/curl'
import { parseHttpArgs, type HttpAgentAction } from '../../shared/http/agentArgs'
import type { HttpApi } from '../../shared/http/api'
import { HTTP_METHODS, type Caller, type HttpRequest, type HttpSettings, type RunConfig, type SendRequest, type SendResult, type Workspace } from '../../shared/http/types'
import type { PaneRegistry } from '../paneRegistry'
import { confineToProject } from './agentFiles'
import { collectionPaths, findFolder, requestPaths } from './agentPaths'

export interface HttpAgentBridgeDeps {
  api: HttpApi
  panes: PaneRegistry
  settings(): HttpSettings
  /** Masks known secret values. The service's public API must already mask its results. */
  mask?(text: string): string
  startRun?(config: RunConfig, caller: Extract<Caller, { kind: 'agent' }>): Promise<string>
  approveMutation?(input: SendRequest): Promise<boolean>
}

function fail(code: string, message: string): never { throw Object.assign(new Error(message), { code }) }
const BODY_LIMIT = 20 * 1024
const capBody = (text: string): string => new TextDecoder().decode(Buffer.from(text).subarray(0, BODY_LIMIT), { stream: true })

export class HttpAgentBridge {
  private readonly limiter = new RateLimiter()
  private readonly last = new Map<string, SendResult[]>()

  constructor(private readonly deps: HttpAgentBridgeDeps) {}

  forgetPane(paneId: string): void {
    this.limiter.forget(paneId)
    this.last.delete(paneId)
  }

  async handle(request: CliRequest): Promise<CliReply> {
    try {
      const identity = this.deps.panes.authenticate(request.pane?.id, request.pane?.token)
      if (!identity || identity.agent === 'shell') fail('unauthorized', 'Run this from an agent pane Dawsha started; a valid pane id and secret are required.')
      if (this.deps.settings().agentAccess === 'off') fail('http_access_off', 'HTTP agent access is off in Settings > HTTP.')
      const parsed = parseHttpArgs(request.args.slice(1))
      if (!parsed.ok) fail('bad_request', parsed.error)
      const caller: AgentCaller = { ...identity, agent: identity.agent }
      const bucket = ['send', 'run', 'runner'].includes(parsed.action.kind) ? 'prompt' : 'other'
      if (!this.limiter.take(caller.paneId, bucket, Date.now()).ok) fail('rate_limited', 'Too many HTTP commands from this pane. Try again in one minute.')
      return this.reply({ ok: true, result: await this.run(parsed.action, caller) })
    } catch (error) {
      const cause = error as Error & { code?: string }
      return this.reply({ ok: false, error: { code: cause.code ?? 'other', message: cause.message ?? 'HTTP command failed.' } })
    }
  }

  private reply(envelope: unknown): CliReply {
    const mask = this.deps.mask ?? ((text: string) => text)
    const clean = JSON.stringify(envelope, (_key, value: unknown) => typeof value === 'string' ? mask(value) : value)
    const ok = (envelope as { ok: boolean }).ok
    return { ok, exit: ok ? 0 : 1, out: clean }
  }

  private caller(caller: AgentCaller): Extract<Caller, { kind: 'agent' }> {
    return { kind: 'agent', paneId: caller.paneId, agent: caller.agent, title: caller.agent }
  }

  private environment(workspace: Workspace, name?: string): string | null {
    if (!name) return workspace.activeEnvironmentId
    return workspace.environments.find(env => env.id === name || env.name === name)?.id ?? fail('bad_request', `No HTTP environment named '${name}'.`)
  }

  private async run(action: HttpAgentAction, caller: AgentCaller): Promise<unknown> {
    const api = this.deps.api
    const projectDir = caller.cwd
    if (action.kind === 'last') return (this.last.get(caller.paneId) ?? []).slice(0, action.count)
    if (action.kind === 'mock') return this.mock(action, caller)
    const workspace = await api.load(projectDir)
    if (action.kind === 'envs') return workspace.environments.map(env => ({ id: env.id, name: env.name, active: env.id === workspace.activeEnvironmentId, variables: env.variables.map(({ key, type, enabled }) => ({ key, type, enabled })) }))
    const paths = workspace.collections.flatMap(collection => requestPaths(collection))
    if (action.kind === 'list') return workspace.collections.flatMap(collectionPaths)
    const environmentId = this.environment(workspace, action.environment)
    if (action.kind === 'runner') return this.runner(action, caller, workspace, environmentId)
    const saved = action.kind === 'run' ? paths.find(item => item.path === action.target || item.request.id === action.target) : null
    if (action.kind === 'run' && !saved) fail('bad_request', `No saved HTTP request '${action.target}'. Run dawsha http list.`)
    const request = saved?.request ?? await this.rawRequest(action)
    return this.send({ projectDir, request, collectionId: saved?.collection.id ?? null, environmentId, variables: action.variables, caller: this.caller(caller) })
  }

  private async rawRequest(action: HttpAgentAction): Promise<HttpRequest> {
    if (/^curl\s/i.test(action.target)) {
      try { parseCurl(action.target, { allowFiles: false }) } catch (error) { fail('bad_request', (error as Error).message) }
      const parsed = await this.deps.api.parseCurl(action.target)
      if (!parsed.ok) fail('bad_request', parsed.error)
      return parsed.request
    }
    const match = /^(GET|HEAD|POST|PUT|PATCH|DELETE|OPTIONS)\s+(\S+)$/i.exec(action.target)
    if (!match || !HTTP_METHODS.includes(match[1].toUpperCase() as HttpRequest['method'])) fail('bad_request', 'Send needs a curl command, or METHOD URL.')
    const headers = action.headers.map(header => {
      const at = header.indexOf(':')
      if (at < 1) fail('bad_request', 'Headers must use Name: value.')
      return { key: header.slice(0, at).trim(), value: header.slice(at + 1).trim(), enabled: true }
    })
    return { id: randomUUID(), name: 'Agent request', kind: 'http', method: match[1].toUpperCase() as HttpRequest['method'], url: match[2], params: [], pathVariables: [], headers, body: action.data === undefined ? { type: 'none' } : { type: 'raw', language: 'text', text: action.data }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] }
  }

  private async send(input: SendRequest): Promise<unknown> {
    const result = await this.deps.api.send(input)
    const capped = result.ok ? { ...result, response: { ...result.response, bodyText: result.response.bodyText === null ? null : capBody(result.response.bodyText), bodyFile: null, sent: { ...result.response.sent, bodyPreview: capBody(result.response.sent.bodyPreview) } } } : result
    if (input.caller.kind === 'agent') this.last.set(input.caller.paneId, [capped, ...(this.last.get(input.caller.paneId) ?? [])].slice(0, 100))
    if (!capped.ok) fail(capped.code, capped.message)
    return capped.response
  }

  private async runner(action: HttpAgentAction, caller: AgentCaller, workspace: Workspace, environmentId: string | null): Promise<unknown> {
    const collection = workspace.collections.find(item => item.id === action.target || item.name === action.target.split('/')[0])
    if (!collection) fail('bad_request', 'Collection not found. Run dawsha http list.')
    const folderId = findFolder(collection, action.target)
    if (folderId === undefined) fail('bad_request', 'Folder not found. Run dawsha http list.')
    const requests = requestPaths(collection, folderId)
    const dataFile = action.dataFile ? await confineToProject(caller.cwd, action.dataFile).catch((error: Error) => fail('bad_request', error.message)) : null
    const config: RunConfig = { projectDir: caller.cwd, collectionId: collection.id, folderId, requestIds: requests.map(item => item.request.id), environmentId, iterations: action.iterations, delayMs: 0, dataFile, stopOnFailure: true, keepVariables: false }
    if (this.deps.startRun) return { runId: await this.deps.startRun(config, this.caller(caller)) }
    if (config.dataFile) fail('not_supported', 'Agent runner data files require the collection runner adapter.')
    const responses: unknown[] = []
    for (let iteration = 0; iteration < config.iterations; iteration += 1) {
      for (const item of requests) responses.push(await this.send({ projectDir: caller.cwd, request: item.request, collectionId: collection.id, environmentId, variables: action.variables, caller: this.caller(caller) }))
    }
    return responses
  }

  private async mock(action: HttpAgentAction, caller: AgentCaller): Promise<unknown> {
    if (action.mockAction === 'list') return this.deps.api.mocks(caller.cwd)
    const mock = (await this.deps.api.mocks(caller.cwd)).find(item => item.id === action.target || item.name === action.target)
    if (!mock) fail('bad_request', 'Mock not found. Run dawsha http mock list.')
    const request = await this.rawRequest({ ...action, target: `POST http://127.0.0.1:${mock.port}/${action.mockAction}`, headers: [] })
    const input: SendRequest = { projectDir: caller.cwd, request, collectionId: mock.collectionId, environmentId: null, caller: this.caller(caller) }
    if (!this.deps.approveMutation || !await this.deps.approveMutation(input)) fail('denied', 'Mock server changes require approval from the person.')
    if (action.mockAction === 'start') return this.deps.api.startMock(caller.cwd, mock.id)
    await this.deps.api.stopMock(caller.cwd, mock.id)
    return { stopped: mock.id }
  }
}
