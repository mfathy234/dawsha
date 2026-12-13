import type { HistoryEntry, StoredResponse } from '../../shared/http/types'
import { h } from '../dom'
import { toast } from '../components/toast'
import { clockTime, callerName, formatBytes, formatMs, methodClass, statusTone } from './format'
import { kindOfContentType, contentLabel } from './bodyFormat'
import { codeEditor } from './codeEditor'
import { allHistory } from './historyStore'
import { compareInput, previousRun, whoLabel } from './historyModel'
import { requestFromHistory } from './historyRequest'
import { openDraft } from './httpWorkspace'
import { http } from './httpClient'
import { httpUi } from './httpState'
import { readOnlyTable } from './kvTable'
import { responseViewer } from './responseViewer'
import { asResponse, cachedResponse, loadStoredResponse } from './storedResponse'
import { headersTab, testsTab, timingTab } from './responseTabs'
import { segment } from './ui'

type DetailTab = 'body' | 'headers' | 'tests' | 'timing' | 'request'
const TABS: { id: DetailTab; label: string }[] = [{ id: 'body', label: 'Body' }, { id: 'headers', label: 'Headers' }, { id: 'tests', label: 'Tests' }, { id: 'timing', label: 'Timing' }, { id: 'request', label: 'Request as sent' }]

let tab: DetailTab = 'body'
let mode: 'pretty' | 'raw' = 'pretty'
let comparing: string | null = null
let sideView: { destroy(): void } | null = null

const note = (text: string): HTMLElement => h('div', { class: 'hx-muted', style: 'padding:10px 14px;font-size:12px' }, text)

export function runRow(entry: HistoryEntry, selected: boolean, onPick: () => void, showUrl = false): HTMLElement {
  return h(
    'button',
    { class: `hx-hrun${selected ? ' on' : ''}`, type: 'button', 'data-run-entry': entry.id, 'aria-pressed': String(selected), onClick: onPick },
    h('span', { class: 'hx-mono hx-muted' }, clockTime(entry.at)),
    showUrl ? h('span', { class: 'hx-hrun-url', dir: 'ltr' }, h('b', { class: methodClass(entry.method) }, entry.method), ` ${entry.url}`) : h('span', { class: 'hx-hrun-who', dir: 'auto' }, whoLabel(entry)),
    h('span', { class: `hx-status ${statusTone(entry.status)}` }, entry.status === null ? 'err' : String(entry.status)),
    h('span', { class: 'hx-mono hx-muted' }, formatMs(entry.totalMs)),
    h('span', { class: 'hx-mono hx-muted' }, entry.bodyBytes === null || entry.bodyBytes === undefined ? '' : formatBytes(entry.bodyBytes))
  )
}

async function copyAsCurl(entry: HistoryEntry, stored: StoredResponse | null | undefined): Promise<void> {
  if (!stored?.sent) return
  try {
    const text = await http().snippet(httpUi.state.projectDir, requestFromHistory(entry, stored), null, 'curl', false)
    await navigator.clipboard.writeText(text)
    toast('Copied as cURL. Secrets are shown as dots.', 'info')
  } catch {
    toast('Could not copy that call as cURL.', 'error')
  }
}

function requestView(stored: StoredResponse): HTMLElement {
  const sent = stored.sent
  if (!sent) return note('The request as sent was not kept for this call.')
  const kind = sent.headers.some((row) => /content-type/i.test(row.key) && /json/i.test(row.value)) ? 'json' : kindOfContentType(sent.headers.find((row) => /content-type/i.test(row.key))?.value ?? '', sent.bodyPreview)
  return h('div', { class: 'hx-scroll', style: 'user-select:text' },
    h('div', { class: 'hx-mono', style: 'padding:10px 14px;word-break:break-all', dir: 'ltr' }, `${sent.method} ${sent.url}`),
    readOnlyTable(sent.headers.map((row) => [row.key, row.value, '']), ['Key', 'Value', '']),
    sent.bodyPreview === '' ? note('No body was sent. Secrets are shown as ••••.') : h('div', { style: 'height:200px;display:flex' }, codeEditor({ text: sent.bodyPreview, kind, label: 'Request body as sent', readOnly: true, wrap: true }).el))
}

function bodyView(stored: StoredResponse): HTMLElement {
  if (stored.bodyText === null) return note(`The body is ${formatBytes(stored.bodyBytes)}, larger than the body cap, so it was not kept.`)
  if (stored.bodyText === '') return note('The response had no body.')
  const viewer = responseViewer({ text: stored.bodyText, contentType: stored.contentType }, mode, mode === 'pretty' ? 'Stored response, formatted' : 'Stored response, raw')
  return h('div', { class: 'hx-pretty' }, stored.truncated ? note(`Showing the first part of ${formatBytes(stored.bodyBytes)}.`) : null, viewer.el)
}

function compareView(entry: HistoryEntry, stored: StoredResponse, redraw: () => void): HTMLElement {
  const previous = previousRun(allHistory(), entry)
  if (!previous) return note('There is no earlier run of this request to compare with.')
  loadStoredResponse(previous.id, redraw)
  const before = cachedResponse(previous.id)
  if (before === undefined) return note('Loading the earlier run…')
  if (before === null) return note('The earlier run kept no response to compare with.')
  const input = compareInput(before, stored)
  if (!input) return note('One of the two bodies is too large to compare.')
  const host = h('div', { class: 'hx-diff' })
  void import('../files/sideBySide').then(({ SideBySide }) => {
    sideView?.destroy()
    const dark = document.documentElement.dataset.kind !== 'light'
    const view = new SideBySide(host, { ...input, theme: dark ? 'dark' : 'light' })
    sideView = view
  })
  return h('div', { class: 'hx-pretty' }, h('div', { class: 'hx-muted', style: 'padding:6px 14px;font-size:12px' }, `Left: ${clockTime(previous.at)} (${previous.status ?? 'err'}) · Right: ${clockTime(entry.at)} (${entry.status ?? 'err'})`), h('div', { class: 'hx-scroll' }, host))
}

export function historyDetail(entry: HistoryEntry, redraw: () => void): HTMLElement {
  sideView?.destroy()
  sideView = null
  loadStoredResponse(entry.id, redraw)
  const stored = cachedResponse(entry.id)
  const open = h('button', { class: 'btn ghost small', type: 'button', id: 'hx-open-run', onClick: () => { openDraft(requestFromHistory(entry, stored)); httpUi.set({ page: 'workspace' }, 'page', 'side', 'tabs', 'request', 'response', 'chrome'); toast('Opened as a new request.', 'info') } }, 'Open as new request')
  const copyCurl = h('button', { class: 'btn ghost small', type: 'button', id: 'hx-copy-curl', disabled: !stored?.sent, title: stored?.sent ? 'Copy the request as sent, as a curl command' : 'The request as sent was not kept for this call', onClick: () => void copyAsCurl(entry, stored) }, 'Copy as cURL')
  const copyResponse = h('button', { class: 'btn ghost small', type: 'button', id: 'hx-copy-response', disabled: typeof stored?.bodyText !== 'string' || stored.bodyText === '', onClick: () => void navigator.clipboard.writeText(stored?.bodyText ?? '').then(() => toast('Response copied.', 'info')) }, 'Copy response')
  const hasPrevious = previousRun(allHistory(), entry) !== null
  const compare = h('button', { class: 'btn ghost small', type: 'button', id: 'hx-compare-run', disabled: !hasPrevious || stored === null || stored === undefined, title: hasPrevious ? 'Side by side with the earlier run' : 'No earlier run of this request', 'aria-pressed': String(comparing === entry.id), onClick: () => { comparing = comparing === entry.id ? null : entry.id; redraw() } }, comparing === entry.id ? 'Back to the response' : 'Compare with previous run')
  const head = h('div', { class: 'hx-res-meta', style: 'gap:12px' },
    h('span', { class: `hx-status ${statusTone(entry.status)}` }, entry.status === null ? 'Failed' : `${entry.status} ${stored?.statusText ?? ''}`.trim()),
    h('span', {}, formatMs(entry.totalMs)),
    h('span', {}, entry.bodyBytes === null || entry.bodyBytes === undefined ? '' : formatBytes(entry.bodyBytes)),
    stored ? h('span', { class: 'hx-ctype' }, contentLabel(stored.contentType)) : null,
    h('span', { class: 'hx-muted' }, `${new Date(entry.at).toLocaleString()} · ${callerName(entry.caller)}${entry.runId ? ' · runner' : ''}`),
    h('span', { class: 'hx-grow' }), compare, copyCurl, copyResponse, open)
  let content: HTMLElement
  if (stored === undefined) content = note('Loading the response…')
  else if (stored === null) content = note(entry.status === null ? 'This call failed before a response arrived, so there is nothing stored.' : 'The response was not kept for this call (the runner can skip saving responses).')
  else if (comparing === entry.id) content = compareView(entry, stored, redraw)
  else {
    const response = asResponse(stored)
    const inner = { body: () => h('div', { class: 'hx-pretty' }, h('div', { class: 'hx-subbar' }, segment([{ id: 'pretty', label: 'Pretty' }, { id: 'raw', label: 'Raw' }] as const, mode, (id) => { mode = id; redraw() })), bodyView(stored)), headers: () => headersTab(response), tests: () => testsTab(response, redraw), timing: () => (stored.timing ? timingTab(response) : note('Timing was not kept for this call.')), request: () => requestView(stored) }[tab]()
    content = h('div', { style: 'display:flex;flex-direction:column;flex:1;min-height:0' },
      h('div', { class: 'hx-tabs', style: 'padding:6px 8px', role: 'tablist' }, ...TABS.map((entryTab) => h('button', { class: `hx-tab${tab === entryTab.id ? ' on' : ''}`, type: 'button', role: 'tab', 'aria-selected': String(tab === entryTab.id), 'data-hist-tab': entryTab.id, onClick: () => { tab = entryTab.id; redraw() } }, entryTab.label))),
      inner)
  }
  return h('div', { class: 'hx-hdetail' }, head, content)
}
