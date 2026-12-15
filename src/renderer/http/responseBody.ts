import type { HttpResponse } from '../../shared/http/types'
import { h, icon } from '../dom'
import { toast } from '../components/toast'
import { http } from './httpClient'
import { HX } from './httpIcons'
import { buildJson, countMatches, parseJson, queryPath, toggled, visibleRows, type JsonRow } from './jsonFold'
import { httpUi } from './httpState'
import { contentLabel } from './bodyFormat'
import type { CodeEditor } from './codeEditor'
import { responseViewer } from './responseViewer'
import { segment } from './ui'

const ROW_LIMIT = 4000
let folded: ReadonlySet<string> = new Set()
let foldFor: HttpResponse | null = null
let showAll = false
let parsedText: string | null = null
let parsedValue: ReturnType<typeof parseJson> = { ok: false }
const SEARCH_DELAY_MS = 150

/** The parsed body of the response on screen, kept so a `$.` query does not parse it again on every keystroke. */
function parsedBody(text: string): ReturnType<typeof parseJson> {
  if (parsedText !== text) {
    parsedValue = parseJson(text)
    parsedText = text
  }
  return parsedValue
}

export function highlight(text: string, query: string): Node[] {
  if (query === '') return [document.createTextNode(text)]
  const lower = text.toLowerCase()
  const needle = query.toLowerCase()
  const out: Node[] = []
  let at = 0
  for (let hit = lower.indexOf(needle); hit >= 0; hit = lower.indexOf(needle, at)) {
    out.push(document.createTextNode(text.slice(at, hit)), h('mark', {}, text.slice(hit, hit + needle.length)))
    at = hit + needle.length
  }
  out.push(document.createTextNode(text.slice(at)))
  return out
}

function valueClass(row: JsonRow): string {
  return { string: 'hx-js', number: 'hx-jn', boolean: 'hx-jb', null: 'hx-jb', object: 'hx-jp', array: 'hx-jp' }[row.kind]
}

function jsonRow(row: JsonRow, query: string, refresh: () => void): HTMLElement {
  const fold = row.foldable
    ? h('button', { class: `hx-jfold${row.folded ? ' closed' : ''}`, type: 'button', 'aria-label': row.folded ? 'Expand' : 'Collapse', 'aria-expanded': String(!row.folded), onClick: () => { folded = toggled(folded, row.path); refresh() } }, icon(HX.chev))
    : null
  const key = row.key === null ? null : [h('span', { class: 'hx-jk' }, ...highlight(`"${row.key}"`, query)), h('span', { class: 'hx-jp' }, ': ')]
  const tail = row.folded && row.count > 0 ? h('span', { class: 'hx-muted' }, ` ${row.count} ${row.kind === 'array' ? 'items' : 'keys'}`) : null
  return h('div', { class: 'hx-jrow', style: `--d:${row.depth}` }, fold, ...(key ?? []), h('span', { class: valueClass(row) }, ...highlight(row.text, query)), row.comma ? h('span', { class: 'hx-jp' }, ',') : null, tail)
}

export function jsonView(text: string, query: string): HTMLElement {
  const parsed = parseJson(text)
  if (!parsed.ok) return h('pre', { class: 'hx-code', style: 'white-space:pre-wrap', dir: 'auto' }, ...highlight(text, query))
  const root = h('div', { class: 'hx-json' })
  const result = query.startsWith('$') ? queryPath(parsed.value, query) : null
  const tree = buildJson(parsed.value)
  const draw = (): void => {
    const rows = visibleRows(tree, folded)
    const shown = showAll ? rows : rows.slice(0, ROW_LIMIT)
    root.replaceChildren(
      ...(result ? [h('div', { class: 'hx-muted', style: 'padding-bottom:6px' }, result.found ? `${query} → ${JSON.stringify(result.value)}` : `${query} matches nothing`)] : []),
      ...shown.map((row) => jsonRow(row, result ? '' : query, draw)),
      ...(rows.length > shown.length ? [h('button', { class: 'btn ghost small', type: 'button', onClick: () => { showAll = true; draw() } }, `Show all ${rows.length} lines`)] : [])
    )
  }
  draw()
  return root
}

function previewView(response: HttpResponse): HTMLElement {
  if (!response.contentType.includes('html')) return h('div', { class: 'hx-empty' }, h('div', {}, h('p', {}, 'Preview renders HTML responses in a sandboxed frame with scripts off. This response is not HTML, so use Pretty or Raw.')))
  return h('iframe', { class: 'hx-preview', sandbox: '', srcdoc: response.bodyText ?? '', title: 'Response preview', referrerpolicy: 'no-referrer' })
}

async function saveBody(response: HttpResponse): Promise<void> {
  const source = response.bodyText !== null ? { text: response.bodyText } : response.bodyFile ? { bodyFile: response.bodyFile } : null
  if (!source) return
  const suggestedName = response.contentType.includes('json') ? 'response.json' : response.contentType.includes('html') ? 'response.html' : response.contentType.includes('xml') ? 'response.xml' : 'response.txt'
  try {
    const saved = await http().saveFile({ purpose: 'response-body', suggestedName, source })
    if (saved) toast(`Saved ${saved}.`, 'info')
  } catch {
    toast('The body could not be saved.', 'error')
  }
}

export function bodyTab(response: HttpResponse): HTMLElement {
  if (foldFor !== response) {
    foldFor = response
    folded = new Set()
    showAll = false
  }
  const { resMode, search } = httpUi.state
  if (response.bodyText === null) {
    return h('div', { class: 'hx-empty' }, h('div', {}, h('h3', {}, 'The body was saved to a file'), h('p', {}, 'It is larger than the body cap, so it was not loaded into the window.'), h('p', { class: 'hx-mono', style: 'user-select:text;word-break:break-all' }, response.bodyFile ?? ''), response.bodyFile ? h('div', { style: 'display:flex;gap:8px;justify-content:center' }, h('button', { class: 'btn', type: 'button', onClick: () => void saveBody(response) }, 'Save a copy…'), h('button', { class: 'btn', type: 'button', onClick: () => void navigator.clipboard.writeText(response.bodyFile ?? '').then(() => toast('Path copied.', 'info')) }, 'Copy path')) : null))
  }
  const text = response.bodyText
  const kind = contentLabel(response.contentType)
  const body = h('div', { class: 'hx-pretty' })
  let viewer: CodeEditor | null = null
  const note = h('div', { class: 'hx-muted', style: 'padding:4px 12px;font-size:12px' })
  const fill = (): void => {
    const query = httpUi.state.search
    if (resMode === 'preview') {
      viewer = null
      return body.replaceChildren(h('div', { class: 'hx-scroll' }, previewView(response)))
    }
    if (!viewer) {
      viewer = responseViewer({ text, contentType: response.contentType }, resMode, resMode === 'pretty' ? 'Response body, formatted' : 'Response body, raw')
      body.replaceChildren(note, viewer.el)
    }
    const path = resMode === 'pretty' && query.startsWith('$') ? parsedBody(text) : null
    const result = path && path.ok ? queryPath(path.value, query) : null
    note.hidden = result === null
    note.textContent = result ? (result.found ? `${query} → ${JSON.stringify(result.value)}` : `${query} matches nothing`) : ''
    viewer.search(query.startsWith('$') ? '' : query)
  }
  const find = h('input', { type: 'text', value: search, placeholder: 'Search or $.items[1]', 'aria-label': 'Search the response', spellcheck: 'false', style: 'all:unset;font-size:12px;width:100%' })
  let searchTimer: number | undefined
  find.addEventListener('input', () => {
    window.clearTimeout(searchTimer)
    searchTimer = window.setTimeout(() => { httpUi.set({ search: find.value }, 'chrome'); fill() }, SEARCH_DELAY_MS)
  })
  find.addEventListener('keydown', (event) => { if (event.key === 'Enter') { event.preventDefault(); fill() } })
  const hits = search !== '' && !search.startsWith('$') ? countMatches(text, search) : 0
  const bar = h(
    'div',
    { class: 'hx-subbar' },
    segment([{ id: 'pretty', label: 'Pretty' }, { id: 'raw', label: 'Raw' }, { id: 'preview', label: 'Preview' }] as const, resMode, (id) => httpUi.set({ resMode: id }, 'response')),
    h('span', { class: 'hx-ctype', title: 'Content type' }, kind),
    h('span', { class: 'hx-grow' }),
    h('span', { class: 'hx-field', style: 'display:flex;align-items:center;gap:4px;height:24px;padding:0 8px;width:170px' }, icon(HX.search), find),
    hits > 0 ? h('span', { class: 'hx-muted' }, `${hits}`) : null,
    h('button', { class: 'hx-icon', type: 'button', 'aria-label': 'Copy body', title: 'Copy body', onClick: () => void navigator.clipboard.writeText(text).then(() => toast('Body copied.', 'info')) }, icon(HX.copy)),
    h('button', { class: 'hx-icon', type: 'button', 'aria-label': 'Save body to a file', title: 'Save body to a file', onClick: () => void saveBody(response) }, icon(HX.import))
  )
  fill()
  return h('div', { style: 'display:flex;flex-direction:column;flex:1;min-height:0' }, bar, body)
}
