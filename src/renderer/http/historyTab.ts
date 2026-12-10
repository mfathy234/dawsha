import type { HttpRequest } from '../../shared/http/types'
import { h } from '../dom'
import { historyDetail, runRow } from './historyDetail'
import { allHistory, ensureHistory } from './historyStore'
import { currentTab, httpUi } from './httpState'

const picked = new Map<string, string>()

export function historyEditor(request: HttpRequest): HTMLElement {
  ensureHistory()
  const tab = currentTab()
  const runs = allHistory().filter((entry) => entry.requestId === request.id && (tab?.collectionId ?? null) === (entry.collectionId ?? null))
  if (runs.length === 0) return h('div', { class: 'hx-empty' }, h('div', {}, h('h3', {}, 'No runs yet'), h('p', {}, 'Every time this request is sent, by you, an agent or the runner, it is listed here with its response.')))
  const selected = runs.find((entry) => entry.id === picked.get(request.id)) ?? runs[0]
  const redraw = (): void => httpUi.set({}, 'request')
  return h('div', { class: 'hx-reqhist' },
    h('div', { class: 'hx-hlist', role: 'list', 'aria-label': 'Runs of this request' }, ...runs.map((entry) => runRow(entry, entry.id === selected.id, () => { picked.set(request.id, entry.id); redraw() }))),
    historyDetail(selected, redraw))
}
