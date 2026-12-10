import { HTTP_METHODS, type HttpMethod, type HttpRequest } from '../../shared/http/types'
import { promptDialog } from '../components/dialogs'
import { h, icon } from '../dom'
import { authEditor } from './authEditor'
import { bodyEditor } from './bodyEditor'
import { methodClass } from './format'
import { cancelActive, commitUrl, editActive, pasteCurl, saveActive, sendActive, setReqTab, setUrl, toggleCode } from './httpActions'
import { HX } from './httpIcons'
import { currentTab, currentResponse, httpUi, type ReqTab } from './httpState'
import { autoHeaders, headersEditor, paramsEditor } from './paramsEditor'
import { region } from './region'
import { asKind, hasContent, withMethod } from './requestModel'
import { scriptsEditor } from './scriptsEditor'
import { historyEditor } from './historyTab'
import { settingsEditor } from './settingsEditor'
import { openMenu, type MenuEntry } from './menus'
import { isDirty } from './tabsModel'
import { requestPath } from './treeModel'
import { hxGhost, hxIconButton, kbd } from './ui'
import { variableField } from './variableField'
import { websocketPane } from './websocketPane'

const TABS: { id: ReqTab; label: string }[] = [{ id: 'params', label: 'Params' }, { id: 'auth', label: 'Authorization' }, { id: 'headers', label: 'Headers' }, { id: 'body', label: 'Body' }, { id: 'scripts', label: 'Scripts' }, { id: 'settings', label: 'Settings' }, { id: 'history', label: 'History' }]

function methodEntries(request: HttpRequest): MenuEntry[] {
  return [
    ...HTTP_METHODS.map((method): MenuEntry => ({ label: method, tick: request.kind === 'http' && request.method === method, onSelect: () => editActive((draft) => withMethod(asKind(draft, 'http'), method as HttpMethod), 'request') })),
    { separator: true },
    { title: 'Other request types' },
    { label: 'GraphQL', tick: request.kind === 'graphql', onSelect: () => editActive((draft) => asKind(draft, 'graphql'), 'request') },
    { label: 'WebSocket', tick: request.kind === 'websocket', onSelect: () => editActive((draft) => asKind(draft, 'websocket'), 'request') },
    { label: 'gRPC', hint: 'later', disabled: true, onSelect: () => undefined }
  ]
}

const methodLabel = (request: HttpRequest): string => (request.kind === 'graphql' ? 'GraphQL' : request.kind === 'websocket' ? 'WebSocket' : request.method)

export function crumbs(): HTMLElement {
  return region('div', 'hx-crumbs', ['tabs'], (el) => {
    const tab = currentTab()
    if (!tab) return el.replaceChildren()
    const { workspace, layout, drawer } = httpUi.state
    const collection = workspace?.collections.find((entry) => entry.id === tab.collectionId)
    const trail = collection && tab.draft.id in collection.requests ? requestPath(collection, tab.draft.id) : collection ? [collection.name] : ['Not saved yet']
    const name = h('button', { class: 'hx-ghost small', type: 'button', id: 'hx-name', title: 'Rename', onClick: () => void promptDialog({ title: 'Rename request', label: 'Name', initial: tab.draft.name, confirmLabel: 'Rename' }).then((value) => { if (value) editActive((draft) => ({ ...draft, name: value })) }) }, h('b', { dir: 'auto' }, tab.draft.name))
    el.replaceChildren(
      ...trail.flatMap((part) => [h('span', { dir: 'auto' }, part), h('span', {}, '/')]),
      name,
      ...(isDirty(tab) ? [h('span', { class: 'hx-muted' }, '· unsaved')] : []),
      h('div', { class: 'hx-bar' },
        hxGhost([icon(HX.save), 'Save ', kbd('Ctrl S')], () => void saveActive(), '', { 'aria-label': 'Save request' }),
        hxIconButton('Response below', HX.stack, () => httpUi.set({ layout: 'stack' }, 'request', 'response'), layout === 'stack'),
        hxIconButton('Response beside', HX.side, () => httpUi.set({ layout: 'side' }, 'request', 'response'), layout === 'side'),
        hxIconButton('Code snippet (Ctrl+Alt+K)', HX.code, toggleCode, drawer === 'code'))
    )
  })
}

export function urlLine(): HTMLElement {
  return region('div', 'hx-reqline', ['request'], (el) => {
    const tab = currentTab()
    if (!tab) return el.replaceChildren()
    const focused = el.contains(document.activeElement)
    const previous = document.activeElement instanceof HTMLInputElement && document.activeElement.id === 'hx-url' ? document.activeElement : null
    const caret = previous ? ([previous.selectionStart, previous.selectionEnd] as const) : null
    const request = tab.draft
    const sending = currentResponse().kind === 'sending'
    const method = h('button', { class: `hx-method ${methodClass(request.kind === 'graphql' ? 'GQL' : request.kind === 'websocket' ? 'WS' : request.method)}`, type: 'button', id: 'hx-method', 'aria-haspopup': 'menu', 'aria-expanded': 'false', 'aria-label': `Method: ${methodLabel(request)}`, onClick: () => openMenu(method, methodEntries(httpUi.state.tabs.tabs.find((entry) => entry.id === tab.id)?.draft ?? request), 190) }, methodLabel(request), icon(HX.chev))
    const input = h('input', { type: 'text', id: 'hx-url', value: request.url, spellcheck: 'false', autocomplete: 'off', dir: 'ltr', 'aria-label': 'URL, or paste a curl', placeholder: request.kind === 'websocket' ? 'wss://…' : 'Enter a URL, or paste a curl' })
    input.addEventListener('input', () => setUrl(input.value))
    // Leaving the URL by clicking elsewhere (a request in the sidebar) commits after that click lands, so the redraw does not swallow it.
    input.addEventListener('change', () => { const value = input.value; afterPointer(() => commitUrl(value)) })
    input.addEventListener('paste', (event) => {
      const text = event.clipboardData?.getData('text') ?? ''
      if (!/^\s*curl(\.exe)?\s/i.test(text)) return
      event.preventDefault()
      void pasteCurl(text)
    })
    input.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' || event.isComposing) return
      event.preventDefault()
      commitUrl(input.value)
      void sendActive()
    })
    const send = request.kind === 'websocket' ? null : sending ? h('button', { class: 'hx-btn', type: 'button', style: 'height:32px', onClick: () => void cancelActive() }, 'Cancel') : h('button', { class: 'hx-primary', type: 'button', id: 'hx-send', 'aria-label': 'Send', onClick: () => void sendActive() }, 'Send ', kbd('Ctrl ⏎'))
    const field = h('div', { class: 'hx-url' }, variableField(input))
    el.replaceChildren(...(send ? [method, field, send] : [method, field]))
    if (focused) {
      input.focus()
      if (caret?.[0] != null && caret[1] != null) input.setSelectionRange(caret[0], caret[1])
    }
  })
}

function tabCount(request: HttpRequest, id: ReqTab): Node | null {
  switch (id) {
    case 'params':
      return count(hasContent(request.params) + request.pathVariables.length)
    case 'headers':
      return count(hasContent(request.headers) + autoHeaders(request).length)
    case 'body':
      return null
    case 'scripts':
      return count([request.scripts.preRequest, request.scripts.postResponse].filter((text) => text.trim() !== '').length)
    default:
      return null
  }
}

const count = (value: number): Node | null => (value > 0 ? h('span', { class: 'hx-n' }, String(value)) : null)

export function requestStrip(): HTMLElement {
  return region('div', 'hx-tabs', ['request', 'tabs'], (el) => {
    const tab = currentTab()
    if (!tab || tab.draft.kind === 'websocket') return el.replaceChildren()
    const { reqTab } = httpUi.state
    el.setAttribute('role', 'tablist')
    el.replaceChildren(...TABS.map((entry) => h('button', { class: `hx-tab${entry.id === reqTab ? ' on' : ''}`, type: 'button', role: 'tab', 'aria-selected': String(entry.id === reqTab), 'data-req-tab': entry.id, onClick: () => setReqTab(entry.id) }, entry.label, tabCount(tab.draft, entry.id))))
  })
}

export function requestContent(): HTMLElement {
  return region('div', 'hx-scroll', ['request'], (el) => {
    const tab = currentTab()
    if (!tab || tab.draft.kind === 'websocket') return el.replaceChildren()
    const { reqTab } = httpUi.state
    const editor = { params: paramsEditor, auth: authEditor, headers: headersEditor, body: bodyEditor, scripts: scriptsEditor, settings: settingsEditor, history: historyEditor }[reqTab]
    el.setAttribute('role', 'tabpanel')
    el.replaceChildren(editor(tab.draft))
  })
}

export function requestArea(): HTMLElement {
  const area = h('div', { class: 'hx-reqarea' })
  const strip = requestStrip()
  const content = requestContent()
  const socket = region('div', 'hx-ws', ['request'], (el) => {
    const tab = currentTab()
    el.hidden = tab?.draft.kind !== 'websocket'
    area.classList.toggle('ws', !el.hidden)
    strip.hidden = !el.hidden
    content.hidden = !el.hidden
    if (tab && !el.hidden) el.replaceChildren(websocketPane(tab.draft))
    else el.replaceChildren()
  })
  area.append(strip, content, socket)
  return area
}

let pointerHeld = false
window.addEventListener('pointerdown', () => { pointerHeld = true }, true)
window.addEventListener('pointerup', () => { setTimeout(() => { pointerHeld = false }, 0) }, true)

/** Runs now, or just after the pressed pointer's click when one is in progress. */
function afterPointer(run: () => void): void {
  if (!pointerHeld) return run()
  let done = false
  const finish = (): void => { if (done) return; done = true; window.removeEventListener('pointerup', onUp, true); setTimeout(run, 0) }
  const onUp = (): void => finish()
  window.addEventListener('pointerup', onUp, true)
  setTimeout(finish, 1500)
}
