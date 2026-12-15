import type { HttpApi, ImportResult, Unsubscribe, WsEvent } from '../../shared/http/api'
import {
  DEFAULT_HTTP_SETTINGS,
  type ApprovalAnswer,
  type Collection,
  type CookieRow,
  type EnvVariable,
  type Environment,
  type HistoryEntry,
  type HttpApproval,
  type HttpRequest,
  type HttpResponse,
  type HttpSettings,
  type MockHit,
  type MockServer,
  type OpenTabs,
  type RunConfig,
  type RunProgress,
  type RunRecord,
  type SaveFileRequest,
  type SendRequest,
  type SendResult,
  type StoredResponse,
  type VariableInfo,
  type Workspace
} from '../../shared/http/types'
import { parseCurlText, snippetFor } from './fakeCurl'
import { seedCollections, seedEnvironments, seedGlobals } from './fakeSeed'
import { newId } from './requestModel'
import { applyMove } from './treeModel'

class Emitter<T extends unknown[]> {
  private readonly listeners = new Set<(...args: T) => void>()
  on(listener: (...args: T) => void): Unsubscribe {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }
  emit(...args: T): void {
    for (const listener of [...this.listeners]) listener(...args)
  }
}

interface Store {
  collections: Collection[]
  environments: Environment[]
  globals: EnvVariable[]
  active: string | null
  mocks: MockServer[]
}

const SAMPLE_BODY = {
  items: [
    { serviceType: 'Ocr', provider: 'OCR.Space', unit: 'Page', balance: 120, lowStockThreshold: 25, alertsEnabled: true },
    { serviceType: 'Sms', provider: 'TAQNYAT', unit: 'Message', balance: 5, lowStockThreshold: 10, alertsEnabled: true },
    { serviceType: 'WhatsApp', provider: 'TAQNYAT', unit: 'Conversation', balance: 0, lowStockThreshold: 10, alertsEnabled: false }
  ],
  page: 1,
  pageSize: 20,
  total: 3,
  synced: true
}

const COOKIES: CookieRow[] = [{ name: 'session', value: '7f2a91', domain: 'localhost', path: '/', expires: null, httpOnly: true, secure: true }]

const wait = (ms: number): Promise<void> => new Promise((resolve) => window.setTimeout(resolve, ms))

export interface FakeHttpApi extends HttpApi {
  emitApproval(partial?: Partial<HttpApproval>): HttpApproval
  savedFiles: { name: string; request: SaveFileRequest }[]
}

export function createFakeHttpApi(): FakeHttpApi {
  const stores = new Map<string, Store>()
  const secrets = new Map<string, string>()
  const history: HistoryEntry[] = []
  const stored = new Map<string, StoredResponse>()
  const tabs = new Map<string, OpenTabs>()
  const savedFiles: FakeHttpApi['savedFiles'] = []
  const cancelled = new Set<string>()
  let approvals: HttpApproval[] = []
  let settings: HttpSettings = { ...DEFAULT_HTTP_SETTINGS }
  const onRun = new Emitter<[RunProgress]>()
  const onHit = new Emitter<[string, MockHit]>()
  const onWs = new Emitter<[WsEvent]>()
  const onApprovals = new Emitter<[HttpApproval[]]>()
  const onHistoryEvent = new Emitter<[HistoryEntry]>()
  const onChanged = new Emitter<[string | null]>()
  const runs = new Map<string, boolean>()
  const pastRuns = new Map<string, RunRecord[]>()

  const storeFor = (projectDir: string | null): Store => {
    const key = projectDir ?? '::personal'
    let found = stores.get(key)
    if (!found) {
      const environments = seedEnvironments()
      for (const environment of environments) for (const entry of environment.variables) if (entry.type === 'secret') secrets.set(`${environment.id}:${entry.key}`, entry.currentValue)
      found = { collections: seedCollections(projectDir), environments, globals: seedGlobals(), active: 'env-local', mocks: [{ id: 'mock-1', name: 'Service stock mock', collectionId: 'col-stock', port: 4010, delayMs: 120, running: false }] }
      stores.set(key, found)
    }
    return found
  }
  const replaceCollection = (store: Store, collection: Collection): void => {
    store.collections = store.collections.some((entry) => entry.id === collection.id) ? store.collections.map((entry) => (entry.id === collection.id ? collection : entry)) : [...store.collections, collection]
  }
  const collectionOf = (store: Store, id: string): Collection => store.collections.find((entry) => entry.id === id) ?? store.collections[0]
  const masked = (environment: Environment): Environment => ({ ...environment, variables: environment.variables.map((entry) => (entry.type === 'secret' ? { ...entry, currentValue: '' } : entry)) })
  const keepSecrets = (environment: Environment): void => {
    for (const entry of environment.variables) if (entry.type === 'secret' && entry.currentValue !== '') secrets.set(`${environment.id}:${entry.key}`, entry.currentValue)
  }
  const resolveUrl = (store: Store, request: HttpRequest, environmentId: string | null): string => {
    const environment = store.environments.find((entry) => entry.id === environmentId)
    const lookup = (name: string): string | undefined => [...(environment?.variables ?? []), ...store.globals].find((entry) => entry.key === name && entry.type === 'default')?.currentValue
    const url = request.url.replace(/\{\{(\$?\w+)\}\}/g, (match, name: string) => lookup(name) ?? match)
    return request.pathVariables.reduce((text, row) => text.replace(`:${row.key}`, row.value), url)
  }

  const record = (request: SendRequest, url: string, status: number | null, totalMs: number | null, kept?: StoredResponse): void => {
    const entry: HistoryEntry = { id: newId('hist'), at: Date.now(), method: request.request.method, url, status, totalMs, bodyBytes: kept?.bodyBytes ?? null, caller: request.caller, paneId: request.caller.paneId ?? null, requestId: request.request.id, collectionId: request.collectionId }
    history.unshift(entry)
    if (kept) stored.set(entry.id, kept)
    onHistoryEvent.emit(entry)
  }

  const finishRun = (config: RunConfig, runId: string, collection: Collection, progress: RunProgress): void => {
    const key = config.projectDir ?? '::personal'
    const environment = storeFor(config.projectDir).environments.find((entry) => entry.id === config.environmentId)
    const record: RunRecord = { runId, at: Date.now(), collectionId: collection.id, collectionName: collection.name, folderName: config.folderId ? collection.folders[config.folderId]?.name ?? null : null, environmentName: environment?.name ?? null, caller: { kind: 'user' }, iterations: config.iterations, progress }
    pastRuns.set(key, [record, ...(pastRuns.get(key) ?? [])].slice(0, 50))
    onRun.emit(progress)
  }

  const api: FakeHttpApi = {
    async load(projectDir): Promise<Workspace> {
      const store = storeFor(projectDir)
      return { projectDir, collections: store.collections, environments: store.environments.map(masked), globals: store.globals.map((entry) => (entry.type === 'secret' ? { ...entry, currentValue: '' } : entry)), activeEnvironmentId: store.active }
    },
    async saveCollection(projectDir, collection) {
      const store = storeFor(projectDir)
      const existing = store.collections.find((entry) => entry.id === collection.id)
      const next: Collection = { dir: `${projectDir ?? '~/dawsha'}/.dawsha/http/${collection.name.toLowerCase().replace(/\W+/g, '-')}`, requests: {}, folders: {}, ...existing, ...collection } as Collection
      replaceCollection(store, next)
      return next
    },
    async deleteCollection(projectDir, collectionId) {
      const store = storeFor(projectDir)
      store.collections = store.collections.filter((entry) => entry.id !== collectionId)
    },
    async saveFolder(projectDir, collectionId, parentId, folder) {
      const store = storeFor(projectDir)
      const collection = collectionOf(store, collectionId)
      const isNew = !collection.folders[folder.id]
      const folders = { ...collection.folders, [folder.id]: folder }
      const attach = (order: readonly string[]): string[] => (isNew ? [...order, folder.id] : [...order])
      if (parentId === null) replaceCollection(store, { ...collection, folders, order: attach(collection.order) })
      else replaceCollection(store, { ...collection, folders: { ...folders, [parentId]: { ...folders[parentId], order: attach(folders[parentId].order) } } })
    },
    async deleteFolder(projectDir, collectionId, folderId) {
      const store = storeFor(projectDir)
      const collection = collectionOf(store, collectionId)
      const doomed = new Set<string>()
      const gather = (id: string): void => {
        doomed.add(id)
        for (const child of collection.folders[id]?.order ?? []) gather(child)
      }
      gather(folderId)
      replaceCollection(store, {
        ...collection,
        order: collection.order.filter((id) => !doomed.has(id)),
        folders: Object.fromEntries(Object.entries(collection.folders).filter(([id]) => !doomed.has(id)).map(([id, folder]) => [id, { ...folder, order: folder.order.filter((child) => !doomed.has(child)) }])),
        requests: Object.fromEntries(Object.entries(collection.requests).filter(([id]) => !doomed.has(id)))
      })
    },
    async saveRequest(projectDir, collectionId, parentId, request) {
      const store = storeFor(projectDir)
      const collection = collectionOf(store, collectionId)
      const isNew = !collection.requests[request.id]
      const requests = { ...collection.requests, [request.id]: request }
      if (!isNew) return replaceCollection(store, { ...collection, requests })
      if (parentId === null) replaceCollection(store, { ...collection, requests, order: [...collection.order, request.id] })
      else replaceCollection(store, { ...collection, requests, folders: { ...collection.folders, [parentId]: { ...collection.folders[parentId], order: [...collection.folders[parentId].order, request.id] } } })
    },
    async deleteRequest(projectDir, collectionId, requestId) {
      const store = storeFor(projectDir)
      const collection = collectionOf(store, collectionId)
      replaceCollection(store, {
        ...collection,
        order: collection.order.filter((id) => id !== requestId),
        folders: Object.fromEntries(Object.entries(collection.folders).map(([id, folder]) => [id, { ...folder, order: folder.order.filter((child) => child !== requestId) }])),
        requests: Object.fromEntries(Object.entries(collection.requests).filter(([id]) => id !== requestId))
      })
    },
    async move(projectDir, collectionId, itemId, parentId, index) {
      const store = storeFor(projectDir)
      replaceCollection(store, applyMove(collectionOf(store, collectionId), itemId, { parentId, index }))
    },
    async saveEnvironment(projectDir, environment) {
      const store = storeFor(projectDir)
      keepSecrets(environment)
      store.environments = store.environments.some((entry) => entry.id === environment.id) ? store.environments.map((entry) => (entry.id === environment.id ? environment : entry)) : [...store.environments, environment]
    },
    async deleteEnvironment(projectDir, environmentId) {
      const store = storeFor(projectDir)
      store.environments = store.environments.filter((entry) => entry.id !== environmentId)
      if (store.active === environmentId) store.active = null
    },
    async saveGlobals(projectDir, globals) {
      storeFor(projectDir).globals = globals
      for (const entry of globals) if (entry.type === 'secret' && entry.currentValue !== '') secrets.set(`globals:${entry.key}`, entry.currentValue)
    },
    async setActiveEnvironment(projectDir, environmentId) {
      storeFor(projectDir).active = environmentId
    },
    async revealSecret(_projectDir, environmentId, key) {
      return secrets.get(`${environmentId}:${key}`) ?? ''
    },
    async send(request): Promise<SendResult> {
      const store = storeFor(request.projectDir)
      const url = resolveUrl(store, request.request, request.environmentId)
      const started = performance.now()
      await wait(request.request.url.includes('slow') ? 4000 : 140)
      const id = request.request.id
      if (cancelled.delete(id)) return { ok: false, code: 'cancelled', message: 'The request was cancelled.', logs: [] }
      if (/refused|localhost:1\b/.test(url)) {
        record(request, url, null, null)
        return { ok: false, code: 'connection_refused', message: `Connection refused: ${url.replace(/^https?:\/\//, '').split('/')[0]}`, logs: [] }
      }
      const totalMs = Math.round(performance.now() - started)
      const bodyText = JSON.stringify(request.request.method === 'POST' ? { ok: true, received: request.request.body.type === 'raw' ? request.request.body.text.length : 0 } : SAMPLE_BODY)
      const tests = [...request.request.scripts.postResponse.matchAll(/pm\.test\((['"])(.+?)\1/g)].map((match) => ({ name: match[2], passed: true }))
      const response: HttpResponse = {
          status: 200,
          statusText: 'OK',
          httpVersion: 'HTTP/1.1',
          headers: [{ key: 'content-type', value: 'application/json; charset=utf-8', enabled: true }, { key: 'server', value: 'Kestrel', enabled: true }, { key: 'content-length', value: String(bodyText.length), enabled: true }],
          bodyText,
          bodyFile: null,
          bodyBytes: bodyText.length,
          contentType: 'application/json',
          timing: { socketMs: 0.4, dnsMs: 1, tcpMs: 2, tlsMs: 9, ttfbMs: Math.max(1, totalMs - 16), downloadMs: 4, totalMs },
          cookies: COOKIES,
          tests,
          logs: [{ level: 'log', text: 'fake api: canned response', phase: 'post' }],
          sent: { method: request.request.method, url, headers: request.request.headers.filter((row) => row.enabled), bodyPreview: request.request.body.type === 'raw' ? request.request.body.text : '' }
      }
      record(request, url, 200, totalMs, { status: 200, statusText: 'OK', contentType: 'application/json', headers: response.headers, bodyText, bodyBytes: bodyText.length, truncated: false, httpVersion: response.httpVersion, timing: response.timing, tests, logs: response.logs, sent: response.sent })
      return { ok: true, response }
    },
    async cancel(_projectDir, requestId) {
      cancelled.add(requestId)
    },
    async history(_projectDir, filter) {
      const text = filter?.text?.toLowerCase()
      return history.filter((entry) => (!filter?.paneId || entry.paneId === filter.paneId) && (!text || entry.url.toLowerCase().includes(text))).slice(0, filter?.limit ?? 200)
    },
    async historyResponse(_projectDir, historyId) {
      return stored.get(historyId) ?? null
    },
    async clearHistory() {
      history.length = 0
      stored.clear()
    },
    async cookies() {
      return COOKIES
    },
    async clearCookies() {
      COOKIES.length = 0
    },
    async fetchOAuthToken() {
      return { ok: true, message: 'New token fetched.', expiresInSec: 3480 }
    },
    async parseCurl(text) {
      return parseCurlText(text)
    },
    async snippet(_projectDir, request, _environmentId, language, includeSecrets) {
      return snippetFor(request, language, includeSecrets)
    },
    async importFrom(): Promise<ImportResult> {
      return { collections: 0, requests: 0, environments: 0, secretsMoved: [], warnings: ['The fake API does not import files.'] }
    },
    async exportCollection() {},
    async pickFile(purpose) {
      return purpose === 'data' ? 'C:/data/stock.csv' : purpose === 'body' ? 'C:/data/logo.png' : null
    },
    async saveFile(request) {
      const name = request.suggestedName.replace(/[\\/:*?"<>|]/g, '_')
      savedFiles.push({ name, request })
      return name
    },
    async loadTabs(projectDir) {
      return tabs.get(projectDir ?? '::personal') ?? { tabs: [], activeId: null }
    },
    async saveTabs(projectDir, next) {
      tabs.set(projectDir ?? '::personal', structuredClone(next))
    },
    async startRun(config: RunConfig) {
      const runId = newId('run')
      runs.set(runId, true)
      const collection = collectionOf(storeFor(config.projectDir), config.collectionId)
      void (async () => {
        const steps: RunProgress['steps'] = []
        const total = config.requestIds.length * config.iterations
        for (let iteration = 1; iteration <= config.iterations; iteration += 1) {
          for (const requestId of config.requestIds) {
            await wait(160)
            if (!runs.get(runId)) return finishRun(config, runId, collection, { runId, done: true, total, steps })
            const request = collection.requests[requestId]
            const failing = iteration === 2 && request?.method === 'GET' && requestId.includes('get')
            steps.push({ iteration, requestId, name: request?.name ?? requestId, method: request?.method ?? 'GET', status: failing ? 404 : 200, totalMs: 60 + steps.length * 11, tests: [{ name: 'Status is 200', passed: !failing, error: failing ? 'expected 404 to equal 200' : undefined }] })
            onRun.emit({ runId, done: false, total, steps: [steps[steps.length - 1]], completed: steps.length, delta: true })
          }
        }
        finishRun(config, runId, collection, { runId, done: true, total, steps: [...steps] })
      })()
      return runId
    },
    async listRuns(projectDir) {
      return structuredClone(pastRuns.get(projectDir ?? '::personal') ?? [])
    },
    async getRun(projectDir, runId) {
      return structuredClone((pastRuns.get(projectDir ?? '::personal') ?? []).find((run) => run.runId === runId) ?? null)
    },
    async describeVariables(projectDir, collectionId, environmentId, names) {
      const store = storeFor(projectDir)
      const environment = store.environments.find((entry) => entry.id === environmentId)
      const collection = store.collections.find((entry) => entry.id === collectionId)
      return [...new Set(names)].map((name): VariableInfo => {
        const found = environment?.variables.find((entry) => entry.key === name) ?? store.globals.find((entry) => entry.key === name)
        if (found) return { name, value: found.type === 'secret' ? null : found.currentValue, secret: found.type === 'secret', source: environment?.variables.includes(found) ? 'environment' : 'globals' }
        const own = collection?.variables.find((entry) => entry.key === name)
        if (own) return { name, value: own.value, secret: false, source: 'collection' }
        return { name, value: null, secret: false, source: name.startsWith('$') ? 'built-in' : 'unset' }
      })
    },
    async stopRun(runId) {
      runs.set(runId, false)
    },
    onRunProgress: (listener) => onRun.on(listener),
    async mocks(projectDir) {
      return storeFor(projectDir).mocks
    },
    async saveMock(projectDir, mock) {
      const store = storeFor(projectDir)
      store.mocks = store.mocks.some((entry) => entry.id === mock.id) ? store.mocks.map((entry) => (entry.id === mock.id ? mock : entry)) : [...store.mocks, mock]
      return mock
    },
    async startMock(projectDir, mockId) {
      const store = storeFor(projectDir)
      store.mocks = store.mocks.map((entry) => (entry.id === mockId ? { ...entry, running: true } : entry))
      window.setTimeout(() => onHit.emit(mockId, { at: Date.now(), method: 'GET', path: '/api/v1/service-stock?page=1', status: 200, exampleName: '200 three services' }), 400)
      return store.mocks.find((entry) => entry.id === mockId)!
    },
    async stopMock(projectDir, mockId) {
      const store = storeFor(projectDir)
      store.mocks = store.mocks.map((entry) => (entry.id === mockId ? { ...entry, running: false } : entry))
    },
    async deleteMock(projectDir, mockId) {
      const store = storeFor(projectDir)
      store.mocks = store.mocks.filter((entry) => entry.id !== mockId)
    },
    async mockLog() {
      return []
    },
    onMockHit: (listener) => onHit.on(listener),
    async wsConnect() {
      const id = newId('ws')
      window.setTimeout(() => onWs.emit({ connectionId: id, kind: 'open', at: Date.now(), text: 'Connected' }), 80)
      return id
    },
    async wsSend(connectionId, text) {
      onWs.emit({ connectionId, kind: 'message-out', at: Date.now(), text })
      window.setTimeout(() => onWs.emit({ connectionId, kind: 'message-in', at: Date.now(), text: `{"type":"ack","echo":${JSON.stringify(text)}}` }), 120)
    },
    async wsClose(connectionId) {
      onWs.emit({ connectionId, kind: 'close', at: Date.now(), text: 'Closed' })
    },
    onWsEvent: (listener) => onWs.on(listener),
    async approvals() {
      return approvals
    },
    async answerApproval(id: string, _answer: ApprovalAnswer) {
      approvals = approvals.filter((entry) => entry.id !== id)
      onApprovals.emit(approvals)
    },
    onApproval: (listener) => onApprovals.on(listener),
    onHistory: (listener) => onHistoryEvent.on(listener),
    onWorkspaceChanged: (listener) => onChanged.on(listener),
    async settings() {
      return settings
    },
    async saveSettings(next) {
      settings = next
    },
    savedFiles,
    emitApproval(partial = {}) {
      const approval: HttpApproval = {
        id: newId('appr'),
        caller: { kind: 'agent', paneId: 'pane-1', agent: 'claude', title: 'Service stock purchase' },
        environmentName: 'local',
        method: 'POST',
        url: 'https://localhost:2007/api/v1/service-stock/purchase',
        bodyPreview: '{ "serviceType": "Sms", "quantity": 5, "unitCost": 2.50 }',
        requestName: 'Service stock / Purchase SMS',
        ...partial
      }
      approvals = [...approvals, approval]
      onApprovals.emit(approvals)
      return approval
    }
  }
  return api
}
