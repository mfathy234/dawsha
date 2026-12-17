import type { ResumeSession } from '../shared/types'
import type { TimelineKind, TimelineRequest } from '../shared/timeline'
import { paneById, folderOfPane, store } from './state'
import { derivePanes } from './derive'
import { sessionIdOf } from './transcriptActions'
import { leaveBoard } from './sessionsLayout'

export function openTimeline(paneId: string): void {
  if (!paneById(store.state, paneId)) return
  leaveBoard()
  store.set((s) => ({
    ...s,
    focusedId: paneId,
    view: 'grid',
    maximizedId: paneId,
    detailsPaneId: null,
    timelinePaneId: paneId,
    sidebarOverride: null
  }))
}

export function closeTimeline(): void {
  if (store.state.timelinePaneId) store.set((s) => ({ ...s, timelinePaneId: null }))
}

export function toggleTimeline(paneId: string): void {
  const open = store.state.timelinePaneId === paneId && store.state.maximizedId === paneId
  if (open) closeTimeline()
  else openTimeline(paneId)
}

/** Where to find a pane's agent session log, or null for a pane with no agent. */
export function timelineRequest(paneId: string): TimelineRequest | null {
  const state = store.state
  const pane = paneById(state, paneId)
  const view = derivePanes(state).find((v) => v.pane.id === paneId)
  const tab = pane?.tabs.find((t) => t.id === view?.primaryTabId)
  const folder = pane ? folderOfPane(state, pane) : null
  if (!pane || !tab || !folder || tab.agent === 'shell' || tab.agent === 'agy') return null
  return { agent: tab.agent, sessionId: sessionIdOf(tab), folder }
}

export interface TimelineIntent {
  scope?: 'all'
  query?: string
  /** A session that is not open in a pane: the panel shows its log, as when a search result is picked there. */
  session?: ResumeSession
  target?: { at: number; kind: TimelineKind; text: string }
}

const intents = new Map<string, TimelineIntent>()

/** Opens a pane's timeline and tells it what to show first: the all-sessions search, or one event of its own session. */
export function openTimelineWith(paneId: string, intent: TimelineIntent): void {
  intents.set(paneId, intent)
  openTimeline(paneId)
}

export function takeTimelineIntent(paneId: string): TimelineIntent | undefined {
  const intent = intents.get(paneId)
  intents.delete(paneId)
  return intent
}
