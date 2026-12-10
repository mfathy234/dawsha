import type { HistoryEntry } from '../../shared/http/types'
import { h, icon } from '../dom'
import { dayLabel } from './format'
import { HX } from './httpIcons'
import { empty } from './ui'
import { historyDetail, runRow } from './historyDetail'
import { allHistory, ensureHistory } from './historyStore'
import { EMPTY_QUERY, filterHistory, methodsIn, type HistoryQuery, type StatusFilter, type WhoFilter } from './historyModel'
import { httpUi } from './httpState'
import { region } from './region'
import { dropdown } from './dropdown'

let query: HistoryQuery = EMPTY_QUERY
let selectedId: string | null = null

const STATUSES: { id: StatusFilter; label: string }[] = [{ id: 'any', label: 'Any status' }, { id: '2xx', label: '2xx success' }, { id: '3xx', label: '3xx redirect' }, { id: '4xx', label: '4xx client error' }, { id: '5xx', label: '5xx server error' }, { id: 'failed', label: 'Failed or 4xx/5xx' }]
const WHO: { id: WhoFilter; label: string }[] = [{ id: 'any', label: 'Anyone' }, { id: 'you', label: 'You' }, { id: 'agent', label: 'Agents' }, { id: 'runner', label: 'Runner' }]

function list(shown: readonly HistoryEntry[], activeId: string | null): HTMLElement {
  const days = new Map<string, HistoryEntry[]>()
  for (const entry of shown) days.set(dayLabel(entry.at), [...(days.get(dayLabel(entry.at)) ?? []), entry])
  return h('div', { class: 'hx-hlist', role: 'list', 'aria-label': 'Past calls' },
    ...[...days].flatMap(([day, entries]) => [h('div', { class: 'hx-day' }, day), ...entries.map((entry) => runRow(entry, entry.id === activeId, () => { selectedId = entry.id; httpUi.set({}, 'page') }, true))]),
    shown.length === 0 ? h('p', { class: 'hx-hint' }, allHistory().length === 0 ? 'Nothing sent yet.' : 'No call matches these filters.') : null)
}

export function historyPage(): HTMLElement {
  return region('div', 'hx-page', ['page'], (el) => {
    if (httpUi.state.page !== 'history') return
    ensureHistory()
    const all = allHistory()
    const shown = filterHistory(all, query)
    const selected = shown.find((entry) => entry.id === selectedId) ?? shown[0] ?? null
    const set = (change: Partial<HistoryQuery>): void => { query = { ...query, ...change }; httpUi.set({}, 'page') }
    const focusedSearch = document.activeElement?.id === 'hx-hist-find'
    const search = h('input', { type: 'text', id: 'hx-hist-find', value: query.text, placeholder: 'Filter by URL, status or who', 'aria-label': 'Filter history', spellcheck: 'false', onInput: (event: Event) => { query = { ...query, text: (event.target as HTMLInputElement).value }; httpUi.set({}, 'page') } })
    const methods = ['any', ...methodsIn(all)].map((method) => ({ id: method, label: method === 'any' ? 'Any method' : method }))
    el.replaceChildren(
      h('div', { class: 'hx-page-head' }, h('h2', {}, 'History'), h('span', { class: 'hx-muted' }, `${shown.length} of ${all.length} calls · kept on this computer`)),
      h('div', { class: 'hx-hfilters' }, h('div', { class: 'hx-search', style: 'margin:0;min-width:220px;flex:1' }, icon(HX.search), search), dropdown('Status', 'hx-hist-status', STATUSES, query.status, (status) => set({ status }), 220), dropdown('Method', 'hx-hist-method', methods, query.method, (method) => set({ method }), 160), dropdown('Who', 'hx-hist-who', WHO, query.who, (who) => set({ who }), 160)),
      h('div', { class: 'hx-history' }, list(shown, selected?.id ?? null), selected ? historyDetail(selected, () => httpUi.set({}, 'page')) : empty('No call to show', 'Calls you or an agent send are kept here, with the full response and the request as sent.', h('button', { class: 'hx-btn', type: 'button', onClick: () => httpUi.set({ page: 'workspace' }, 'page', 'side', 'tabs', 'request', 'response', 'chrome') }, 'Go to requests')))
    )
    if (focusedSearch) { const input = document.getElementById('hx-hist-find') as HTMLInputElement | null; input?.focus(); input?.setSelectionRange(input.value.length, input.value.length) }
  })
}
