import { GOTO_TABS, parseQuery, type GotoTab, type ParsedQuery } from '../../../shared/goto/query'
import { GotoIndex, type GotoHit, type GotoItem } from '../../../shared/goto/index'
import { buildGroups, type ResultGroup } from '../../../shared/goto/results'
import type { SymbolTarget } from '../../../shared/goto/symbols'
import { moveSelection } from '../../../shared/quickPick'
import { lspLanguageFor } from '../../../shared/lsp'
import { h, icon } from '../../dom'
import { ICONS } from '../../icons'
import { findCommand, shortcutFor } from '../../commands/registry'
import { store } from '../../state'
import { LatestGate } from '../asyncGuard'
import type { OutlineItem } from '../editorApi'
import { fileIcon } from '../fileIcon'
import { cancelRemote, loadRemote, noteRecent, outlineIndex, recentItems, syncCommands, syncFiles, workspaceFor } from './sources'
import './goto.css'

export type OpenHow = 'open' | 'split' | 'side'

export interface GotoTarget {
  path: string
  line?: number
  column?: number
}

export interface GotoHost {
  folder(): string | null
  /** The project's place in its repository; file paths in the palette are repo-relative. */
  prefix(): string
  overlay(): HTMLElement
  activePath(): string | null
  outline(): OutlineItem[]
  lineCount(): number
  go(target: GotoTarget, how: OpenHow): void
  restoreFocus(): void
}

export interface GotoOptions {
  query?: string
  tab?: GotoTab
  /** Only the symbols of the open file (Ctrl+Shift+O). */
  scope?: 'file'
}

const REMOTE_DELAY_MS = 150
const ITEM_HEIGHT = 36
const GROUP_HEIGHT = 30
const OVERSCAN = 6

const svg = (body: string): string => `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`
const KIND_ICON = {
  type: svg('<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M12 12l8-4.5 M12 12v9 M12 12L4 7.5"/>'),
  symbol: svg('<path d="M9 4C6 4 6 6 6 8s0 3-3 4c3 1 3 2 3 4s0 4 3 4 M15 4c3 0 3 2 3 4s0 3 3 4c-3 1-3 2-3 4s0 4-3 4"/>'),
  command: svg('<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>'),
  line: svg('<path d="M5 12h14 M13 6l6 6-6 6"/>')
}

type Row = { type: 'group'; group: ResultGroup; shown: number } | { type: 'item'; hit: GotoHit; kind: GotoItem['kind']; position: number }

interface Session {
  el: HTMLElement
  host: GotoHost
  folder: string
  input: HTMLInputElement
  tabs: HTMLElement
  results: HTMLElement
  rows: HTMLElement
  foot: HTMLElement
  tab: GotoTab
  scope: 'file' | null
  outline: GotoIndex
  placeholder: string
  groups: ResultGroup[]
  list: Row[]
  tops: number[]
  items: number[]
  selected: number
  query: ParsedQuery
  gate: LatestGate
  timer: number | undefined
  frame: number | undefined
  close(): void
}

let session: Session | null = null

export const gotoOpen = (): boolean => session !== null

export function closeGoto(): void {
  session?.close()
}

function marked(text: string, ranges: ReadonlyArray<[number, number]>): Array<Node | string> {
  if (!ranges.length) return [text]
  const parts: Array<Node | string> = []
  let at = 0
  for (const [start, end] of ranges) {
    if (start > at) parts.push(text.slice(at, start))
    parts.push(h('mark', {}, text.slice(start, end)))
    at = end
  }
  if (at < text.length) parts.push(text.slice(at))
  return parts
}

const key = (text: string): HTMLElement => h('kbd', {}, text)
const hint = (shortcut: string, label: string): HTMLElement => h('span', {}, key(shortcut), ` ${label}`)

function hintsFor(): Record<'file' | 'symbol' | 'command' | 'type', string> {
  return { file: shortcutFor('files.gotoFiles') ?? '', symbol: shortcutFor('files.gotoSymbols') ?? '', command: '>', type: '' }
}

function rowIcon(hit: GotoHit): HTMLElement {
  const item = hit.item
  if (item.kind === 'file') return fileIcon(typeof item.data === 'string' ? item.data : item.name)
  return icon(item.kind === 'type' ? KIND_ICON.type : item.kind === 'command' ? KIND_ICON.command : KIND_ICON.symbol)
}

function rowRight(item: GotoItem): HTMLElement | null {
  if (item.kind === 'command') {
    const shortcut = (item.data as { shortcut?: string } | undefined)?.shortcut
    return shortcut ? key(shortcut) : null
  }
  if (item.kind === 'file') return null
  return h('span', { class: 'goto-kind' }, (item.data as SymbolTarget | undefined)?.label ?? '')
}

function buildRow(row: Row, selected: boolean, top: number, choose: (position: number) => void): HTMLElement {
  if (row.type === 'group') {
    const count = row.group.id !== 'recent' && session?.tab === 'all' && session.query.text !== '' ? h('span', { class: 'goto-count' }, String(row.shown)) : null
    const side = row.group.hint ? (row.group.id === 'recent' ? h('span', { class: 'goto-group-hint' }, row.group.hint) : /^[A-Z]/.test(row.group.hint) ? key(row.group.hint) : h('span', { class: 'goto-group-hint' }, row.group.hint)) : null
    return h('div', { class: 'goto-group', role: 'presentation', style: `top:${top}px;height:${GROUP_HEIGHT}px` }, row.group.title, count, h('span', { class: 'goto-grow' }), side)
  }
  const item = row.hit.item
  const element = h('button', {
    class: `goto-row${selected ? ' sel' : ''}`, type: 'button', role: 'option', id: `goto-row-${row.position}`, 'aria-selected': String(selected), tabindex: '-1',
    style: `top:${top}px;height:${ITEM_HEIGHT}px`, 'data-kind': item.kind, 'data-position': String(row.position),
    onMousedown: (event: Event) => event.preventDefault(),
    onClick: () => choose(row.position)
  },
  h('span', { class: 'goto-ic' }, rowIcon(row.hit)),
  h('span', { class: 'goto-name' }, ...marked(item.name, row.hit.nameRanges)),
  h('span', { class: 'goto-detail' }, ...marked(item.detail, row.hit.detailRanges)),
  rowRight(item),
  selected ? h('kbd', { class: 'goto-enter' }, 'Enter') : null)
  return element
}

function layout(groups: ResultGroup[]): { list: Row[]; tops: number[]; items: number[]; height: number } {
  const list: Row[] = []
  const tops: number[] = []
  const items: number[] = []
  let top = 0
  for (const group of groups) {
    list.push({ type: 'group', group, shown: group.hits.length })
    tops.push(top)
    top += GROUP_HEIGHT
    for (const hit of group.hits) {
      items.push(list.length)
      list.push({ type: 'item', hit, kind: hit.item.kind, position: items.length - 1 })
      tops.push(top)
      top += ITEM_HEIGHT
    }
  }
  return { list, tops, items, height: top }
}

function lineMessage(state: Session): { target: { line: number; column: number | null } | null; text: string } {
  const total = state.host.lineCount()
  const line = state.query.line
  const path = state.host.activePath()
  if (!path) return { target: null, text: 'Open a file to go to a line in it.' }
  if (!line) return { target: null, text: `Type a line number, like :26 or :26:12. The open file, ${path.slice(path.lastIndexOf('/') + 1)}, has ${total} lines.` }
  return { target: { line: total > 0 ? Math.min(Math.max(line.line, 1), total) : Math.max(line.line, 1), column: line.column }, text: '' }
}

function renderWindow(state: Session): void {
  state.frame = undefined
  const { list, tops } = state
  const scroll = state.results.scrollTop
  const view = state.results.clientHeight || 360
  const from = Math.max(0, firstVisible(tops, scroll) - OVERSCAN)
  const nodes: HTMLElement[] = []
  const selectedRow = state.items[state.selected]
  for (let i = from; i < list.length && tops[i] < scroll + view + OVERSCAN * ITEM_HEIGHT; i++) {
    nodes.push(buildRow(list[i], i === selectedRow, tops[i], (position) => pick(state, position, 'open')))
  }
  state.rows.replaceChildren(...nodes)
}

function firstVisible(tops: number[], scroll: number): number {
  let low = 0
  let high = tops.length - 1
  while (low < high) {
    const middle = (low + high + 1) >> 1
    if (tops[middle] <= scroll) low = middle
    else high = middle - 1
  }
  return Math.max(0, low)
}

function revealSelected(state: Session): void {
  const row = state.items[state.selected]
  if (row === undefined) return
  const top = state.tops[row]
  const bottom = top + ITEM_HEIGHT
  const view = state.results.clientHeight
  if (top < state.results.scrollTop + (row > 0 && state.list[row - 1].type === 'group' ? GROUP_HEIGHT : 0)) state.results.scrollTop = Math.max(0, top - (state.list[row - 1]?.type === 'group' ? GROUP_HEIGHT : 0))
  else if (bottom > state.results.scrollTop + view) state.results.scrollTop = bottom - view
}

function paint(state: Session): void {
  const { query } = state
  const message = query.prefix === ':' && !query.inFile ? lineMessage(state) : null
  const tabs = GOTO_TABS.map(({ tab, label }) => h('button', {
    class: state.query.tab === tab ? 'on' : '', type: 'button', role: 'tab', 'aria-selected': String(state.query.tab === tab), tabindex: '-1',
    onMousedown: (event: Event) => event.preventDefault(),
    onClick: () => setTab(state, tab)
  }, label))
  state.tabs.replaceChildren(...tabs)
  state.tabs.hidden = state.scope === 'file' || query.prefix !== ''
  if (message) {
    state.groups = []
    state.list = []
    state.tops = []
    state.items = message.target ? [0] : []
    state.rows.style.height = '0px'
    state.rows.replaceChildren(message.target
      ? h('button', { class: 'goto-row sel', type: 'button', role: 'option', id: 'goto-row-0', 'aria-selected': 'true', tabindex: '-1', 'data-kind': 'line', style: 'position:static;height:36px', onMousedown: (event: Event) => event.preventDefault(), onClick: () => pick(state, 0, 'open') },
        h('span', { class: 'goto-ic' }, icon(KIND_ICON.line)), h('span', { class: 'goto-name' }, `Go to line ${message.target.line}${message.target.column ? `, column ${message.target.column}` : ''}`),
        h('span', { class: 'goto-detail' }, state.host.activePath()?.split('/').pop() ?? ''), h('kbd', { class: 'goto-enter' }, 'Enter'))
      : h('div', { class: 'goto-empty' }, message.text))
    state.selected = 0
    state.input.setAttribute('aria-activedescendant', message.target ? 'goto-row-0' : '')
    return
  }
  const index = state.query.inFile || state.scope === 'file' ? state.outline : workspaceFor(state.folder).index
  const effective: ParsedQuery = state.scope === 'file' ? { ...query, tab: 'symbols', inFile: true } : query
  state.groups = buildGroups(index, effective, state.scope === 'file' ? [] : recentItems(state.folder), hintsFor())
  const laid = layout(state.groups)
  state.list = laid.list
  state.tops = laid.tops
  state.items = laid.items
  state.rows.style.height = `${laid.height}px`
  if (state.selected >= state.items.length) state.selected = 0
  if (!state.items.length) {
    state.rows.style.height = '0px'
    state.rows.replaceChildren(h('div', { class: 'goto-empty' }, emptyText(state)))
    state.input.setAttribute('aria-activedescendant', '')
    return
  }
  state.results.scrollTop = 0
  renderWindow(state)
  state.input.setAttribute('aria-activedescendant', `goto-row-${state.selected}`)
}

function emptyText(state: Session): string {
  const text = state.query.text
  if (state.scope === 'file') return text ? `No symbol in this file matches "${text}".` : 'This file has no symbols.'
  if (text === '') return 'Nothing to list yet.'
  return `Nothing matches "${text}". Try fewer letters, or the capitals of each word, like OC for OrdersController.`
}

function select(state: Session, position: number): void {
  if (!state.items.length) return
  state.selected = position
  revealSelected(state)
  renderWindow(state)
  state.input.setAttribute('aria-activedescendant', `goto-row-${position}`)
}

function setTab(state: Session, tab: GotoTab): void {
  state.tab = tab
  state.selected = 0
  update(state)
  state.input.focus()
}

function parse(state: Session): ParsedQuery {
  return parseQuery(state.input.value, state.tab)
}

function update(state: Session): void {
  state.query = parse(state)
  state.selected = 0
  paint(state)
  scheduleRemote(state)
}

function scheduleRemote(state: Session): void {
  window.clearTimeout(state.timer)
  const { query } = state
  const wantsSymbols = !state.scope && !query.inFile && query.prefix !== '/' && query.prefix !== '>' && query.prefix !== ':' && (query.tab === 'all' || query.tab === 'types' || query.tab === 'symbols')
  if (!wantsSymbols || query.text === '') { cancelRemote(); state.gate.cancel(); return }
  const ticket = state.gate.begin()
  state.timer = window.setTimeout(() => {
    state.timer = undefined
    const anchor = state.host.activePath()
    void loadRemote({ folder: state.folder, prefix: state.host.prefix(), anchor }, query.text).then((changed) => {
      if (changed && ticket.current() && session === state) paint(state)
    })
  }, REMOTE_DELAY_MS)
}

function currentItem(state: Session): GotoItem | null {
  const row = state.list[state.items[state.selected]]
  return row?.type === 'item' ? row.hit.item : null
}

function pick(state: Session, position: number, how: OpenHow): void {
  state.selected = position
  if (state.query.prefix === ':' && !state.query.inFile) {
    const message = lineMessage(state)
    const path = state.host.activePath()
    if (!message.target || !path) return
    state.close()
    state.host.go({ path, line: message.target.line, column: message.target.column ?? 1 }, 'open')
    return
  }
  const item = currentItem(state)
  if (!item) return
  const host = state.host
  const folder = state.folder
  const fromFile = state.scope === 'file' || state.query.inFile
  state.close()
  if (item.kind === 'command') {
    noteRecent(folder, item)
    const id = (item.data as { id: string }).id
    void findCommand(store.state, id)?.run()
    return
  }
  if (item.kind === 'file') {
    noteRecent(folder, item)
    host.go({ path: item.data as string }, how)
    return
  }
  const target = item.data as { path?: string; line: number; column: number }
  const path = target.path ?? host.activePath()
  if (!path) return
  if (!fromFile) noteRecent(folder, item)
  host.go({ path, line: target.line, column: target.column }, how)
}

function onKey(state: Session, event: KeyboardEvent): void {
  if (event.key === 'Escape') {
    state.close()
  } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    select(state, moveSelection(state.selected, event.key === 'ArrowDown' ? 1 : -1, state.items.length))
  } else if (event.key === 'PageDown' || event.key === 'PageUp') {
    select(state, Math.max(0, Math.min(state.items.length - 1, state.selected + (event.key === 'PageDown' ? 8 : -8))))
  } else if (event.key === 'Enter') {
    pick(state, state.selected, event.ctrlKey || event.metaKey ? 'split' : event.shiftKey ? 'side' : 'open')
  } else if (event.key === 'Tab' && !state.tabs.hidden && !event.ctrlKey && !event.altKey) {
    const at = GOTO_TABS.findIndex((entry) => entry.tab === state.query.tab)
    setTab(state, GOTO_TABS[(at + (event.shiftKey ? -1 : 1) + GOTO_TABS.length) % GOTO_TABS.length].tab)
  } else return
  event.preventDefault()
  event.stopPropagation()
}

function setPrefix(state: Session, prefix: string): void {
  const rest = state.input.value.replace(/^\s*[/#:>]/, '')
  state.input.value = prefix + rest
  state.input.focus()
  state.input.setSelectionRange(state.input.value.length, state.input.value.length)
  update(state)
}

function buildFooter(state: Session): HTMLElement {
  const shortcut = (id: string, fallback: string): string => shortcutFor(id) ?? fallback
  const action = (id: string, fallback: string, label: string, run: () => void): HTMLElement =>
    h('button', { type: 'button', onMousedown: (event: Event) => event.preventDefault(), onClick: run }, key(shortcut(id, fallback)), ` ${label}`)
  return h('div', { class: 'goto-foot' },
    hint('Enter', 'open'), hint('Ctrl+Enter', 'in a split'), hint('Shift+Enter', 'to the side'),
    h('span', { class: 'goto-break' }),
    action('files.gotoFiles', 'Ctrl+Shift+T', 'files only', () => { state.tab = 'all'; state.input.value = '/'; update(state); state.input.focus() }),
    action('files.gotoSymbols', 'Ctrl+Alt+Shift+T', 'symbols', () => { state.input.value = '#'; update(state); state.input.focus() }),
    action('files.symbol', 'Ctrl+Shift+O', 'symbols in this file', () => open(state.host, { scope: 'file' })),
    action('files.line', 'Ctrl+G', 'go to line', () => open(state.host, { query: ':' })))
}

export function open(host: GotoHost, options: GotoOptions = {}): void {
  const folder = host.folder()
  if (!folder) return
  closeGoto()
  const scope = options.scope ?? null
  const placeholder = scope === 'file' ? `Symbols in ${host.activePath()?.split('/').pop() ?? 'this file'}` : 'Search files, types, symbols and commands'
  const input = h('input', { class: 'goto-input', type: 'text', id: 'goto-input', 'aria-label': 'Go to Everything', placeholder, autocomplete: 'off', spellcheck: 'false', role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'goto-results' })
  const tabs = h('div', { class: 'goto-tabs', role: 'tablist' })
  const rows = h('div', { class: 'goto-rows' })
  const results = h('div', { class: 'goto-results', id: 'goto-results', role: 'listbox', 'aria-label': 'Results' }, rows)
  const chips = h('div', { class: 'goto-chips' }, h('span', {}, 'Filter with'),
    ...([['/', 'files'], ['#', 'symbols'], [':', 'line'], ['>', 'commands']] as const).map(([prefix, label]) =>
      h('button', { type: 'button', class: 'goto-chip', onMousedown: (event: Event) => event.preventDefault(), onClick: () => session && setPrefix(session, prefix) }, h('b', {}, prefix), ` ${label}`)))
  chips.hidden = scope === 'file'
  const foot = h('div')
  const el = h('div', { class: 'goto-scrim' },
    h('div', { class: 'goto', role: 'dialog', 'aria-label': 'Go to Everything' },
      h('div', { class: 'goto-in' }, icon(ICONS.search), input, key('Esc')), chips, tabs, results, foot))
  const state: Session = {
    el, host, folder, input, tabs, results, rows, foot, tab: options.tab ?? 'all', scope, outline: outlineIndex(scope || options.query?.startsWith(':') ? host.outline() : []), placeholder,
    groups: [], list: [], tops: [], items: [], selected: 0, query: parseQuery('', 'all'), gate: new LatestGate(), timer: undefined, frame: undefined,
    close: () => {
      if (session !== state) return
      session = null
      window.clearTimeout(state.timer)
      if (state.frame !== undefined) cancelAnimationFrame(state.frame)
      state.gate.cancel()
      cancelRemote()
      document.removeEventListener('mousedown', outside, true)
      el.remove()
      host.restoreFocus()
    }
  }
  const outside = (event: MouseEvent): void => {
    if (!el.querySelector('.goto')?.contains(event.target as Node)) state.close()
  }
  foot.replaceWith(buildFooter(state))
  state.foot = el.querySelector('.goto-foot') as HTMLElement
  input.addEventListener('input', () => update(state))
  el.addEventListener('keydown', (event) => onKey(state, event))
  results.addEventListener('scroll', () => { state.frame ??= requestAnimationFrame(() => renderWindow(state)) })
  session = state
  host.overlay().append(el)
  document.addEventListener('mousedown', outside, true)
  input.value = options.query ?? ''
  input.focus()
  input.setSelectionRange(input.value.length, input.value.length)
  syncCommands(folder)
  state.outline = outlineIndex(host.outline())
  update(state)
  void syncFiles(folder).then(() => { if (session === state) paint(state) })
}

export const supportsLanguageServer = (path: string | null): boolean => path !== null && lspLanguageFor(path) !== null
