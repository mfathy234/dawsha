import { focusPane, showView } from '../actions'
import { derivePanes } from '../derive'
import { paneById, store, type AppState } from '../state'
import { httpUi } from './httpState'

/** The session the HTTP view was opened from, so its tabs row can offer the way back. */
export interface HttpReturn {
  paneId: string
  label: string
}

let pending: HttpReturn | null = null
let current: HttpReturn | null = null

export const httpReturn = (): HttpReturn | null => current

/** The session in front when HTTP opens, so every way in offers the way back, not only the ones that name it. */
export function focusedReturn(state: AppState): HttpReturn | null {
  const view = derivePanes(state).find((candidate) => candidate.pane.id === (state.focusedId ?? state.panes[0]?.id))
  return view ? { paneId: view.pane.id, label: view.title } : null
}

export function returnFor(paneId: string): HttpReturn | undefined {
  const view = derivePanes(store.state).find((candidate) => candidate.pane.id === paneId)
  return view ? { paneId, label: view.title } : undefined
}

/** Opens the HTTP view and remembers where it was opened from. */
export function showHttp(from?: HttpReturn): void {
  pending = from ?? null
  showView('http')
}

export function enterHttp(state: AppState): void {
  const next = pending ?? focusedReturn(state)
  pending = null
  current = next && paneById(store.state, next.paneId) ? next : null
  httpUi.set({}, 'tabs')
}

export function leaveHttp(): void {
  const paneId = current?.paneId
  current = null
  httpUi.set({}, 'tabs')
  if (paneId && paneById(store.state, paneId)) focusPane(paneId)
  else showView('grid')
}
