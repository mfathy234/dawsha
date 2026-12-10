import type { Collection, MockHit, MockServer } from '../../shared/http/types'
import { toast } from '../components/toast'
import { h, icon } from '../dom'
import { methodClass, pathOf } from './format'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { httpUi } from './httpState'
import { newId } from './requestModel'
import { reloadWorkspace } from './httpWorkspace'
import { openMenu } from './menus'
import { confirmDialog } from '../components/dialogs'
import { region } from './region'
import { hxToggle } from './ui'

const hits = new Map<string, MockHit[]>()
let subscribed = false
let loadedFor: string | null | undefined

interface Route {
  method: string
  path: string
  example: string
  rule: string
}

export function routesOf(collection: Collection | undefined): Route[] {
  if (!collection) return []
  return Object.values(collection.requests).flatMap((request) => request.examples.map((example) => ({
    method: request.method,
    path: pathOf(request.url.split('?')[0]),
    example: example.name,
    rule: example.match?.header ? `when header ${example.match.header.key} is ${example.match.header.value || 'present'}` : example.match?.query ? `when query ${example.match.query.key} is ${example.match.query.value || 'present'}` : example.match?.bodyContains ? `when body contains ${example.match.bodyContains}` : 'default'
  })))
}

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

function mockCard(mock: MockServer): HTMLElement {
  const collection = httpUi.state.workspace?.collections.find((entry) => entry.id === mock.collectionId)
  const routes = routesOf(collection)
  const url = `http://localhost:${mock.port}`
  const log = hits.get(mock.id) ?? []
  return h(
    'div',
    { style: 'display:grid;gap:14px;grid-template-columns:1fr 1fr', 'data-mock': mock.id },
    h('div', { class: 'hx-card', style: 'grid-column:1/-1;display:flex;align-items:center;gap:14px;padding:12px 14px;flex-wrap:wrap' },
      hxToggle(mock.running, `${mock.running ? 'Stop' : 'Start'} ${mock.name}`, () => void toggle(mock)),
      h('div', { style: 'flex:1;min-width:180px' }, h('div', { style: 'font-weight:500', dir: 'auto' }, mock.name), h('div', { class: 'hx-muted hx-mono', style: 'font-size:12px' }, mock.running ? `${url} · serving ${routes.length} routes from ${routes.length} examples` : 'stopped')),
      h('span', { class: 'hx-muted' }, 'Port'), numberField(mock.port, 'Port', mock.running, (value) => void change(mock, { port: value }).then(refresh)),
      h('span', { class: 'hx-muted' }, 'Delay'), numberField(mock.delayMs, 'Delay in ms', false, (value) => void change(mock, { delayMs: value })),
      h('span', { class: 'hx-muted' }, 'Unmatched'), h('span', { class: 'hx-field', style: 'padding:3px 8px' }, '404 with a hint'),
      h('button', { class: 'hx-btn', type: 'button', onClick: () => void navigator.clipboard.writeText(url).then(() => toast(`Copied ${url}`, 'info')) }, icon(HX.copy), 'Copy URL'),
      h('button', { class: 'hx-btn', type: 'button', onClick: () => void useAsEnvironment(mock) }, 'Use as environment'),
      h('button', { class: 'hx-ghost danger', type: 'button', 'data-delete-mock': mock.id, onClick: () => void remove(mock) }, 'Delete…')),
    h('div', { class: 'hx-card' }, h('div', { style: 'padding:12px 14px 4px;font-weight:500' }, 'Routes'), h('table', { class: 'hx-kv', 'aria-label': 'Routes' }, h('thead', {}, h('tr', {}, ...['Method', 'Path', 'Example', 'Match rule'].map((text) => h('th', {}, text)))), h('tbody', {}, ...routes.map((route) => h('tr', {}, h('td', { class: `ro ${methodClass(route.method)}` }, route.method), h('td', { class: 'ro hx-mono', title: route.path }, route.path), h('td', { class: 'ro', style: 'font-family:var(--font-ui)' }, route.example), h('td', { class: 'ro hx-muted', style: 'font-family:var(--font-ui)' }, route.rule))))), routes.length === 0 ? h('p', { class: 'hx-hint' }, 'This collection has no saved examples. Use "Save as example" on a response.') : null),
    h('div', { class: 'hx-card' }, h('div', { style: 'padding:12px 14px 4px;font-weight:500' }, 'Calls ', h('span', { class: 'hx-muted', style: 'font-weight:400' }, 'live')), h('table', { class: 'hx-kv', 'aria-label': 'Calls' }, h('thead', {}, h('tr', {}, ...['Time', 'Request', 'Status', 'Served'].map((text) => h('th', {}, text)))), h('tbody', { 'data-hit-log': mock.id }, ...log.map(hitRow))), log.length === 0 ? h('p', { class: 'hx-hint' }, mock.running ? 'Waiting for the first call.' : 'Start the server to see calls.') : null)
  )
}

const hitRow = (hit: MockHit): HTMLElement => h('tr', {}, h('td', { class: 'ro hx-muted' }, new Date(hit.at).toLocaleTimeString([], { hour12: false })), h('td', { class: 'ro hx-mono', title: hit.path }, h('span', { class: methodClass(hit.method) }, hit.method), ` ${hit.path}`), h('td', { class: 'ro', style: `color:${hit.status < 300 ? 'var(--hx-green)' : 'var(--danger)'}` }, String(hit.status)), h('td', { class: 'ro hx-muted', style: 'font-family:var(--font-ui)' }, hit.exampleName ?? 'no example matches'))

export function mocksPage(): HTMLElement {
  if (!subscribed) {
    subscribed = true
    http().onMockHit((id, hit) => {
      hits.set(id, [hit, ...(hits.get(id) ?? [])].slice(0, 100))
      httpUi.set({}, 'page')
    })
  }
  return region('div', 'hx-page', ['page'], (el) => {
    if (loadedFor !== httpUi.state.projectDir) {
      loadedFor = httpUi.state.projectDir
      void refresh()
    }
    const collections = httpUi.state.workspace?.collections ?? []
    const add = h('button', { class: 'hx-btn', type: 'button', id: 'hx-new-mock', 'aria-haspopup': 'menu', onClick: () => openMenu(add, collections.map((collection) => ({ label: collection.name, onSelect: () => void http().saveMock(httpUi.state.projectDir, { id: newId('mock'), name: `${collection.name} mock`, collectionId: collection.id, port: nextPort(), delayMs: 0, running: false }).then(refresh) })), 240) }, icon(HX.plus), 'New mock server')
    el.replaceChildren(
      h('div', { class: 'hx-page-head' }, h('h2', {}, 'Mock servers'), h('span', { class: 'hx-muted' }, 'serve saved examples on a local port'), h('span', { class: 'hx-grow' }), add),
      h('div', { class: 'hx-page-body', style: 'display:grid;gap:14px;align-content:start' }, ...httpUi.state.mocks.map(mockCard), httpUi.state.mocks.length === 0 ? h('div', { class: 'hx-empty' }, h('div', {}, h('h3', {}, 'No mock servers'), h('p', {}, 'Create one from a collection that has saved examples.'))) : null)
    )
  })
}

