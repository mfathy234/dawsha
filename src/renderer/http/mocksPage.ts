import type { HttpMethod, MockHit, MockServer } from '../../shared/http/types'
import { toast } from '../components/toast'
import { h, icon } from '../dom'
import { MOCK_METHODS, MOCK_STATUS_CODES, editRoute, newRoute, parentOf, routeLabel, routesOf, testPath, type MockRoute } from '../../shared/http/mockRoutes'
import { dropdown } from './dropdown'
import { methodClass } from './format'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { httpUi } from './httpState'
import { newId } from './requestModel'
import { newCollection, reloadWorkspace } from './httpWorkspace'
import { openMenu } from './menus'
import { confirmDialog } from '../components/dialogs'
import { region } from './region'
import { empty, hxToggle } from './ui'
import './toolPages.css'

const hits = new Map<string, MockHit[]>()
let subscribed = false
let loadedFor: string | null | undefined

const selected = new Map<string, { requestId: string; exampleId: string }>()
const replies = new Map<string, { status: number; ms: number; body: string } | { error: string }>()
const seeded = new Set<string>()
const LOG_LIMIT = 100

async function refresh(): Promise<void> {
  const mocks = await http().mocks(httpUi.state.projectDir)
  httpUi.set({ mocks }, 'page', 'chrome')
}

async function change(mock: MockServer, patch: Partial<MockServer>): Promise<void> {
  const saved = await http().saveMock(httpUi.state.projectDir, { ...mock, ...patch })
  httpUi.set((state) => ({ mocks: state.mocks.map((entry) => (entry.id === mock.id ? saved : entry)) }), 'page', 'chrome')
}

async function toggle(mock: MockServer): Promise<void> {
  if (mock.running) await http().stopMock(httpUi.state.projectDir, mock.id)
  else {
    try {
      await http().startMock(httpUi.state.projectDir, mock.id)
    } catch (error) {
      toast(error instanceof Error ? error.message : `Port ${mock.port} could not be used.`, 'error')
    }
  }
  await refresh()
}

function nextPort(): number {
  const used = new Set(httpUi.state.mocks.map((mock) => mock.port))
  let port = 4010
  while (used.has(port)) port += 1
  return port
}

async function remove(mock: MockServer): Promise<void> {
  const ok = await confirmDialog({ title: 'Delete mock server?', body: `This deletes the mock server "${mock.name}"${mock.running ? ' and stops it' : ''}. The collection and its examples are not touched.`, confirmLabel: `Delete ${mock.name}` })
  if (!ok) return
  await http().deleteMock(httpUi.state.projectDir, mock.id)
  hits.delete(mock.id)
  await refresh()
}

async function useAsEnvironment(mock: MockServer): Promise<void> {
  const url = `http://localhost:${mock.port}`
  await http().saveEnvironment(httpUi.state.projectDir, { id: newId('env'), name: 'mock', variables: [{ key: 'baseUrl', type: 'default', sharedValue: url, currentValue: url, enabled: true }] })
  await reloadWorkspace()
  toast(`Added environment "mock" with baseUrl = ${url}`, 'info')
}

function numberField(value: number, label: string, disabled: boolean, onCommit: (value: number) => void): HTMLElement {
  const input = h('input', { class: 'hx-cell hx-mono', type: 'number', min: '0', value: String(value), 'aria-label': label, disabled, style: 'width:80px;text-align:end' })
  input.addEventListener('change', () => {
    const next = Math.max(0, Math.round(Number(input.value)))
    input.value = String(Number.isFinite(next) ? next : value)
    onCommit(Number(input.value))
  })
  return h('span', { class: 'hx-field' }, input)
}

async function saveRoute(mock: MockServer, route: MockRoute, patch: { method?: HttpMethod; path?: string; status?: number; body?: string }): Promise<void> {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === mock.collectionId)
  const request = collection?.requests[route.requestId]
  if (!collection || !request) return
  try {
    await http().saveRequest(httpUi.state.projectDir, collection.id, parentOf(collection, request.id), editRoute(request, route.exampleId, patch))
    await reloadWorkspace()
  } catch (error) {
    toast(error instanceof Error ? error.message : 'The route could not be saved.', 'error')
  }
}

async function addRoute(mock: MockServer, existing: readonly MockRoute[]): Promise<void> {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === mock.collectionId)
  if (!collection) return
  const taken = new Set(existing.map((route) => route.path))
  let n = existing.length + 1
  while (taken.has(`/api/route-${n}`)) n += 1
  const request = newRoute({ request: newId('req'), example: newId('ex') }, 'GET', `/api/route-${n}`)
  await http().saveRequest(httpUi.state.projectDir, collection.id, null, request)
  selected.set(mock.id, { requestId: request.id, exampleId: request.examples[0].id })
  await reloadWorkspace()
}

async function removeRoute(mock: MockServer, route: MockRoute): Promise<void> {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === mock.collectionId)
  const request = collection?.requests[route.requestId]
  if (!collection || !request) return
  const label = routeLabel(route)
  const ok = await confirmDialog({ title: 'Remove route?', body: `This removes ${label} from the collection "${collection.name}", so the mock stops answering it. The request is deleted with it unless it has other examples.`, confirmLabel: `Remove ${label}` })
  if (!ok) return
  if (request.examples.length > 1) await http().saveRequest(httpUi.state.projectDir, collection.id, parentOf(collection, request.id), { ...request, examples: request.examples.filter((example) => example.id !== route.exampleId) })
  else await http().deleteRequest(httpUi.state.projectDir, collection.id, request.id)
  selected.delete(mock.id)
  await reloadWorkspace()
}

async function sendTest(mock: MockServer, route: MockRoute): Promise<void> {
  const started = performance.now()
  try {
    const response = await fetch(`http://localhost:${mock.port}${testPath(route.path)}`, { method: route.method })
    const body = (await response.text()).slice(0, 64 * 1024)
    replies.set(mock.id, { status: response.status, ms: Math.round(performance.now() - started), body })
  } catch {
    replies.set(mock.id, { error: `Could not reach http://localhost:${mock.port}. Start the server first.` })
  }
  httpUi.set({}, 'page')
}

function currentRoute(mock: MockServer, routes: readonly MockRoute[]): MockRoute | undefined {
  const pick = selected.get(mock.id)
  return routes.find((route) => route.requestId === pick?.requestId && route.exampleId === pick.exampleId) ?? routes[0]
}

function routeEditor(mock: MockServer, route: MockRoute, body: string): HTMLElement {
  const path = h('input', { class: 'hx-cell hx-mono hx-mock-path', type: 'text', value: route.path, spellcheck: 'false', 'aria-label': 'Route path' })
  path.addEventListener('change', () => void saveRoute(mock, route, { path: path.value }))
  const text = h('textarea', { class: 'hx-tool-area hx-mock-body', spellcheck: 'false', 'aria-label': 'JSON response' }, body)
  text.addEventListener('change', () => void saveRoute(mock, route, { body: text.value }))
  const reply = replies.get(mock.id)
  return h('div', { class: 'hx-mock-edit' },
    h('div', { class: 'hx-mock-line' },
      dropdown('Method', 'hx-mock-method', MOCK_METHODS.map((method) => ({ id: method, label: method })), route.method, (method) => void saveRoute(mock, route, { method }), 120),
      h('span', { class: 'hx-field hx-mock-pathbox' }, path),
      dropdown('Status', 'hx-route-status', [...new Set([...MOCK_STATUS_CODES, route.status])].map((code) => ({ id: String(code), label: `Status ${code}` })), String(route.status), (code) => void saveRoute(mock, route, { status: Number(code) }), 150)),
    h('div', { class: 'hx-mock-line' }, h('h3', { class: 'hx-mock-sub' }, 'JSON response'), h('span', { class: 'hx-grow' }),
      h('button', { class: 'btn ghost danger', type: 'button', 'data-remove-route': route.requestId, onClick: () => void removeRoute(mock, route) }, 'Remove route…'),
      h('button', { class: 'hx-primary', type: 'button', id: 'hx-mock-send', disabled: !mock.running, title: mock.running ? undefined : 'Start the server to send a test request', onClick: () => void sendTest(mock, route) }, icon(HX.run), 'Send test request')),
    text,
    reply ? h('div', { class: 'hx-mock-reply', id: 'hx-mock-reply' }, 'error' in reply ? reply.error : `${reply.status} in ${reply.ms} ms`, 'error' in reply ? null : h('pre', { class: 'hx-tool-pre' }, reply.body)) : null)
}

function mockCard(mock: MockServer): HTMLElement {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === mock.collectionId)
  const routes = routesOf(collection)
  const route = currentRoute(mock, routes)
  const example = route ? collection?.requests[route.requestId]?.examples.find((entry) => entry.id === route.exampleId) : undefined
  const url = `http://localhost:${mock.port}`
  const log = hits.get(mock.id) ?? []
  return h(
    'div',
    { class: 'hx-mock', 'data-mock': mock.id },
    h('div', { class: 'hx-card hx-mock-head' },
      h('div', { class: 'hx-mock-row' },
        hxToggle(mock.running, `${mock.running ? 'Stop' : 'Start'} ${mock.name}`, () => void toggle(mock)),
        h('div', { class: 'hx-mock-title' }, h('div', { style: 'font-weight:500', dir: 'auto' }, mock.name), h('div', { class: 'hx-muted hx-mono', style: 'font-size:12px' }, mock.running ? `${url} · serving ${routes.length} routes from ${routes.length} examples` : 'stopped')),
        h('button', { class: 'btn', type: 'button', onClick: () => void navigator.clipboard.writeText(url).then(() => toast(`Copied ${url}`, 'info')) }, icon(HX.copy), 'Copy URL'),
        h('button', { class: 'btn', type: 'button', onClick: () => void useAsEnvironment(mock) }, 'Use as environment'),
        h('button', { class: 'btn ghost danger', type: 'button', 'data-delete-mock': mock.id, onClick: () => void remove(mock) }, 'Delete…')),
      h('div', { class: 'hx-mock-row settings' },
        h('span', { class: 'hx-muted' }, 'Port'), numberField(mock.port, 'Port', mock.running, (value) => void change(mock, { port: value }).then(refresh)),
        h('span', { class: 'hx-muted' }, 'Latency'), numberField(mock.delayMs, 'Delay in ms', false, (value) => void change(mock, { delayMs: value })), h('span', { class: 'hx-muted' }, 'ms'),
        h('span', { class: 'hx-muted' }, 'Unmatched'), h('span', { class: 'hx-field', style: 'padding:3px 8px' }, '404 with a hint'))),
    h('div', { class: 'hx-card hx-mock-main' },
      h('aside', { class: 'hx-mock-routes', 'aria-label': 'Routes' },
        h('div', { class: 'hx-card-title' }, 'Routes'),
        ...routes.map((entry) => h('button', { class: `hx-mock-route${entry === route ? ' picked' : ''}`, type: 'button', 'data-route': routeLabel(entry), 'aria-pressed': String(entry === route), onClick: () => { selected.set(mock.id, { requestId: entry.requestId, exampleId: entry.exampleId }); httpUi.set({}, 'page') } }, h('span', { class: methodClass(entry.method) }, entry.method), h('span', { class: 'hx-mock-route-path hx-mono' }, entry.path))),
        h('button', { class: 'btn ghost', type: 'button', id: 'hx-mock-add', disabled: !collection, onClick: () => void addRoute(mock, routes) }, icon(HX.plus), 'Add route')),
      route && example ? routeEditor(mock, route, example.body) : h('p', { class: 'hx-hint' }, 'This collection has no routes yet. Add one, or use "Save as example" on a response.')),
    h('div', { class: 'hx-card hx-mock-card hx-mock-calls' }, h('div', { class: 'hx-card-title' }, 'Calls ', h('span', { class: 'hx-muted' }, 'live')), h('table', { class: 'hx-kv auto', 'aria-label': 'Calls' }, h('thead', {}, h('tr', {}, ...['Time', 'Request', 'Status', 'Served'].map((text) => h('th', {}, text)))), h('tbody', { 'data-hit-log': mock.id }, ...log.map(hitRow))), log.length === 0 ? h('p', { class: 'hx-hint', 'data-hit-hint': mock.id }, mock.running ? 'Waiting for the first call.' : 'Start the server to see calls.') : null)
  )
}

const hitRow = (hit: MockHit): HTMLElement => h('tr', {}, h('td', { class: 'ro hx-muted' }, new Date(hit.at).toLocaleTimeString([], { hour12: false })), h('td', { class: 'ro hx-mono', title: hit.path }, h('span', { class: methodClass(hit.method) }, hit.method), ` ${hit.path}`), h('td', { class: 'ro', style: `color:${hit.status < 300 ? 'var(--hx-green)' : 'var(--danger)'}` }, String(hit.status)), h('td', { class: 'ro hx-muted', style: 'font-family:var(--font-ui)' }, hit.exampleName ?? 'no example matches'))

export function mocksPage(): HTMLElement {
  if (!subscribed) {
    subscribed = true
    http().onMockHit((id, hit) => {
      hits.set(id, [hit, ...(hits.get(id) ?? [])].slice(0, LOG_LIMIT))
      const body = document.querySelector(`[data-hit-log="${CSS.escape(id)}"]`)
      if (!body) return
      document.querySelector(`[data-hit-hint="${CSS.escape(id)}"]`)?.remove()
      body.prepend(hitRow(hit))
      while (body.childElementCount > LOG_LIMIT) body.lastElementChild?.remove()
    })
  }
  return region('div', 'hx-page', ['page'], (el) => {
    if (loadedFor !== httpUi.state.projectDir) {
      loadedFor = httpUi.state.projectDir
      void refresh()
    }
    for (const mock of httpUi.state.mocks) {
      if (seeded.has(mock.id) || !mock.running) continue
      seeded.add(mock.id)
      void http().mockLog(httpUi.state.projectDir, mock.id).then((log) => {
        if (log.length === 0 || (hits.get(mock.id)?.length ?? 0) >= log.length) return
        hits.set(mock.id, log.slice(0, LOG_LIMIT))
        httpUi.set({}, 'page')
      }).catch(() => undefined)
    }
    const collections = httpUi.state.workspace?.collections ?? []
    const add = h('button', { class: 'btn', type: 'button', id: 'hx-new-mock', 'aria-haspopup': 'menu', onClick: () => openMenu(add, collections.map((collection) => ({ label: collection.name, onSelect: () => void http().saveMock(httpUi.state.projectDir, { id: newId('mock'), name: `${collection.name} mock`, collectionId: collection.id, port: nextPort(), delayMs: 0, running: false }).then(refresh) })), 240) }, icon(HX.plus), 'New mock server')
    el.replaceChildren(
      h('div', { class: 'hx-page-head' }, h('h2', {}, 'Mock servers'), h('span', { class: 'hx-muted' }, 'serve saved examples on a local port'), h('span', { class: 'hx-grow' }), add),
      h('div', { class: 'hx-page-body hx-mocks' }, ...httpUi.state.mocks.map(mockCard), httpUi.state.mocks.length === 0 ? empty('No mock servers', 'A mock server answers with the examples saved in a collection, so you can build against an API that does not exist yet.', ...((httpUi.state.workspace?.collections.length ?? 0) === 0 ? [h('button', { class: 'btn', type: 'button', onClick: () => void newCollection() }, icon(HX.plus), 'New collection')] : [])) : null)
    )
  })
}

