import { inventoryAgent } from '../shared/chatInventory'
import { recordPaneNotice } from './notificationHistory'
import { api } from './api'
import { paneVisible } from './attention'
import { derivePanes, primaryTab, type PaneView } from './derive'
import { sessionNote } from './sessionNotes'
import { store, folderOfPane, type AppState } from './state'
import { sessionIdOf } from './transcriptActions'
import { notifyAttribution } from '../shared/notifyContent'
import { parsePlanLabel } from '../shared/planProgress'
import { sessionState } from '../shared/sessionState'
import { TODO_FEED_MAX, applyTodoChanges, todoDisplay, type TodoChange, type TodoDisplay, type TodoFeedRequest, type TodoProgress } from '../shared/todoFeed'
import { stepTodoWatches, type TodoEvent, type TodoWatch } from '../shared/todoNotify'

const CHECK_MS = 2000

let held: ReadonlyMap<string, TodoProgress> = new Map()
let version = 0
let requestKey = ''
let watches: ReadonlyMap<string, TodoWatch> = new Map()
/** Panes the feed has answered for since this page loaded; a baseline is only taken from a real answer. */
const answered = new Set<string>()

/** Changes whenever any session's list does, so the sidebar knows to redraw. */
export const todoFeedVersion = (): number => version

/**
 * A session's to-do list for its tab, row and card: the feed's, which covers every open session, else the plan the
 * open chat noticed.
 */
export function paneTodo(paneId: string): TodoDisplay | null {
  const progress = held.get(paneId)
  if (progress) return todoDisplay(progress)
  const note = sessionNote(paneId)
  const plan = parsePlanLabel(note.plan)
  return plan ? { ...plan, current: note.planNow, complete: false } : null
}

const watchable = (view: PaneView): boolean => inventoryAgent(view.agent)

function requestFor(state: AppState, view: PaneView): TodoFeedRequest | null {
  if (!inventoryAgent(view.agent)) return null
  const sessionId = sessionIdOf(primaryTab(view.pane))
  const folder = folderOfPane(state, view.pane)
  return sessionId && folder ? { paneId: view.pane.id, agent: view.agent, sessionId, folder } : null
}

function syncWatch(state: AppState, views: readonly PaneView[]): void {
  const requests = views.map((view) => requestFor(state, view)).filter((request): request is TodoFeedRequest => request !== null).slice(0, TODO_FEED_MAX)
  const key = JSON.stringify(requests)
  if (key === requestKey) return
  requestKey = key
  api.todoFeed.watch(requests)
}

function announce(view: PaneView, event: TodoEvent, state: AppState): void {
  const settings = state.settings
  if (!settings.sessionInfo.notifications) return
  if (event.kind === 'done' && (!settings.notifyTodoDone || (state.windowFocused && paneVisible(state, view)))) return
  if (event.kind === 'stuck' && !settings.notifyTodoStuck) return
  recordPaneNotice(view.pane.id, `${event.title}. ${view.title}`, 'done', view.project?.name)
  api.notify({ paneId: view.pane.id, title: event.title, body: view.title, attribution: notifyAttribution(view.project?.name, view.agent), sound: settings.sessionInfo.sound })
}

function watchTodos(state: AppState, views: readonly PaneView[]): void {
  const watched = views.filter(watchable)
  const panes = watched.map((view) => ({
    paneId: view.pane.id,
    progress: held.get(view.pane.id) ?? null,
    canStall: sessionState({ status: view.status, attention: view.attention }) === 'working'
  }))
  const step = stepTodoWatches(watches, answered, panes, Date.now())
  watches = step.watches
  for (const { paneId, event } of step.events) {
    const view = watched.find((candidate) => candidate.pane.id === paneId)
    if (view) announce(view, event, state)
  }
  const live = new Set(panes.map((pane) => pane.paneId))
  for (const paneId of [...answered]) if (!live.has(paneId)) answered.delete(paneId)
}

function check(): void {
  const state = store.state
  if (!state.ready) return
  const views = derivePanes(state)
  syncWatch(state, views)
  watchTodos(state, views)
}

/** A quiet log timestamp moving is no reason to redraw: only what a tab, row or card shows is. */
const looksDifferent = (before: TodoProgress | undefined, after: TodoProgress | null): boolean =>
  !before || !after ? (before ?? null) !== after : before.done !== after.done || before.total !== after.total || before.current !== after.current

function receive(changes: TodoChange[]): void {
  const redraw = changes.some((change) => looksDifferent(held.get(change.paneId), change.progress))
  held = applyTodoChanges(held, changes)
  if (redraw) {
    version += 1
    store.set((state) => ({ ...state }))
  }
  check()
}

/** Asks the main process to follow the to-do list of every open Claude and Codex session, and notifies when one finishes or a step stalls. */
export function installTodoFeed(): void {
  api.todoFeed.onChanges(receive)
  window.setInterval(check, CHECK_MS)
  check()
}
