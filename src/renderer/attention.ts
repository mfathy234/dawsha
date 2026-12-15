import { stepContextNotice, type ContextNotice } from '../shared/contextWarning'
import { initialAttention, stepAttention, type Attention, type AttentionMemory } from '../shared/attention'
import { detectPermissionPrompt, parsePermissionDetail } from '../shared/permissionPrompt'
import { askingLine, notifyAttribution, replySnippet } from '../shared/notifyContent'
import { canAnswerNotification } from '../shared/notificationAction'
import { api } from './api'
import { answerPermission, focusPaneFromNotification, permissionTail } from './actions'
import { peekSession } from './peekActions'
import { derivePanes, type PaneView } from './derive'
import { store, type AppState } from './state'
import { getTerminal } from './terminals'
import { toast } from './components/toast'
import { recordPaneNotice } from './notificationHistory'
import { installLimitNotices } from './limitNotices'
import { installAccounts } from './accounts/accountsClient'
import { boardShowing } from './sessionsLayout'
import { markedNeedsYou } from './needsYou'
import { updateCareMany } from './sessionCare'
import { activityDetection, noteScreen, titleOf } from './ptyActivity'
import { detectionOptions } from './agentDetection'
import { explainDetection } from '../shared/agentRules/engine'

const PROMPT_POLL_MS = 1500
const PROMPT_TAIL_ROWS = 24
const CLOCK_MS = 15_000

const memories = new Map<string, AttentionMemory>()
const contextMemories = new Map<string, ContextNotice>()
let lastLookKey = ''

export function paneVisible(state: AppState, view: PaneView): boolean {
  if (state.view !== 'grid') return false
  if (boardShowing(state)) return true
  return state.maximizedId === null || state.maximizedId === view.pane.id
}

function notifyText(view: PaneView, kind: 'done' | 'needs'): { title: string; body: string; attribution: string } {
  const attribution = notifyAttribution(view.project?.name, view.agent)
  if (kind === 'needs') {
    const detail = parsePermissionDetail(permissionTail(view.pane.id))
    return { title: `${view.title} needs you`, body: askingLine(detail), attribution }
  }
  const reply = getTerminal(view.primaryTabId)?.prompts.replyText()
  const snippet = reply && !reply.fromScreen ? replySnippet(reply.text) : null
  return { title: `${view.title} is done`, body: snippet ?? 'Finished and waiting for you.', attribution }
}

function notifyContext(state: AppState, view: PaneView): void {
  const key = view.primaryTabId
  const unseen = !state.windowFocused || !paneVisible(state, view)
  const step = stepContextNotice(contextMemories.get(key) ?? { notified: false }, view.info.contextPercent, unseen)
  contextMemories.set(key, step.memory)
  if (!step.notify || view.info.contextPercent === null) return
  recordPaneNotice(view.pane.id, `${view.title} context is ${Math.round(view.info.contextPercent)}% full`, 'limit', view.project?.name)
  if (!state.settings.sessionInfo.notifications) return
  api.notify({
    paneId: view.pane.id,
    title: `${view.title} context is ${Math.round(view.info.contextPercent)}% full`,
    body: 'Run /compact or start a fresh session.',
    attribution: notifyAttribution(view.project?.name, view.agent),
    sound: state.settings.sessionInfo.sound
  })
}

/** Reads the screens as they are now, without touching the store, for the moment what the user is looking at changes. */
function waitingNow(views: readonly PaneView[], state: AppState): Record<string, boolean> {
  const fresh: Record<string, boolean> = { ...state.waiting }
  for (const view of views) {
    const tab = view.pane.tabs.find((t) => t.id === view.primaryTabId)
    if (!tab || tab.agent === 'shell' || tab.status === 'exited') continue
    const tail = getTerminal(tab.id)?.tailText(PROMPT_TAIL_ROWS) ?? ''
    const blocked = detectPermissionPrompt(tail, tab.agent) || explainDetection(tab.agent, { title: titleOf(tab.id), text: tail }, detectionOptions())?.state === 'blocked'
    if (blocked) fresh[view.pane.id] = true
    else if (!markedNeedsYou((id) => state.panes.some((pane) => pane.id === id)).includes(view.pane.id)) delete fresh[view.pane.id]
  }
  return fresh
}

const sameFlags = (a: Record<string, boolean>, b: Record<string, boolean>): boolean =>
  Object.keys(a).length === Object.keys(b).length && Object.keys(a).every((key) => b[key])

function evaluate(state: AppState): void {
  const views = derivePanes(state)
  const lookKey = `${state.view}|${state.focusedId}|${state.maximizedId}`
  const lookChanged = lookKey !== lastLookKey
  lastLookKey = lookKey
  const waiting = lookChanged ? waitingNow(views, state) : state.waiting
  const next: Record<string, Attention> = {}
  const unreadChanges = new Map<string, { unread: true | undefined }>()
  for (const view of views) {
    const paneId = view.pane.id
    const focused = (boardShowing(state) ? state.boardPeekId : state.focusedId) === paneId
    const visible = paneVisible(state, view)
    const step = stepAttention(memories.get(paneId) ?? initialAttention(), {
      status: view.status,
      waiting: view.fileWaiting || waiting[paneId] === true,
      focused,
      visible,
      windowFocused: state.windowFocused,
      now: Date.now()
    })
    memories.set(paneId, step.memory)
    if (step.memory.attention === 'done' && !view.unread) unreadChanges.set(paneId, { unread: true })
    else if (focused && visible && state.windowFocused && view.unread) unreadChanges.set(paneId, { unread: undefined })
    notifyContext(state, view)
    next[paneId] = step.memory.attention
    if (step.notify === 'done') recordPaneNotice(paneId, `${view.title} is done`, 'done', view.project?.name)
    if (step.notify && state.settings.sessionInfo.notifications) {
      const promptId = step.notify === 'needs' ? getTerminal(view.primaryTabId)?.permissionId() : null
      const permission = promptId ? { tabId: view.primaryTabId, promptId } : undefined
      api.notify({ paneId, ...notifyText(view, step.notify), sound: state.settings.sessionInfo.sound, flash: step.notify !== 'needs', ...(permission ? { permission } : {}) })
    }
  }
  for (const id of [...memories.keys()]) if (!(id in next)) memories.delete(id)
  const known = state.attention
  const same = Object.keys(next).length === Object.keys(known).length && Object.entries(next).every(([k, v]) => known[k] === v)
  if (!same) store.patch({ attention: next })
  if (lookChanged && !sameFlags(waiting, state.waiting)) store.patch({ waiting })
  updateCareMany(unreadChanges)
}

function pollPrompts(): void {
  const state = store.state
  const waiting: Record<string, boolean> = {}
  for (const view of derivePanes(state)) {
    const tab = view.pane.tabs.find((t) => t.id === view.primaryTabId)
    if (!tab || tab.agent === 'shell' || tab.status === 'exited') continue
    const tail = getTerminal(tab.id)?.tailText(PROMPT_TAIL_ROWS) ?? ''
    noteScreen(tab.id, tail)
    if (detectPermissionPrompt(tail, tab.agent) || activityDetection(tab.id, tab.agent)?.state === 'blocked') waiting[view.pane.id] = true
  }
  for (const paneId of markedNeedsYou((id) => state.panes.some((pane) => pane.id === id))) waiting[paneId] = true
  const known = state.waiting
  const same = Object.keys(waiting).length === Object.keys(known).length && Object.keys(waiting).every((k) => known[k])
  if (!same) store.patch({ waiting })
  else if ([...memories.values()].some((memory) => memory.attention === 'needs')) evaluate(store.state)
}

/** Marks a done session as seen, the same way focusing its pane does, without opening it. */
export function acknowledgeAttention(paneId: string): void {
  const memory = memories.get(paneId)
  if (memory && memory.attention === 'done') memories.set(paneId, { ...memory, attention: 'none' })
  if (store.state.attention[paneId] === 'done') store.patch({ attention: { ...store.state.attention, [paneId]: 'none' } })
}

export function installAttention(): void {
  installLimitNotices()
  installAccounts()
  store.subscribe(evaluate)
  setInterval(pollPrompts, PROMPT_POLL_MS)
  setInterval(() => store.patch({ now: Date.now() }), CLOCK_MS)
  const sync = (): void => store.patch({ windowFocused: document.hasFocus() })
  window.addEventListener('focus', sync)
  window.addEventListener('blur', sync)
  sync()
  api.onNotifyClick((paneId, answer) => {
    if (!store.state.panes.some((pane) => pane.id === paneId)) {
      toast('That session is no longer open.', 'info')
      return
    }
    if (answer) {
      const tabId = derivePanes(store.state).find(view => view.pane.id === paneId)?.primaryTabId
      const promptId = tabId ? getTerminal(tabId)?.permissionId() ?? null : null
      if (!canAnswerNotification(answer, tabId, promptId) || !answerPermission(paneId, answer.allow)) {
        toast('That request changed. Open the session to review it.')
      }
    }
    if (answer || store.state.attention[paneId] !== 'needs') focusPaneFromNotification(paneId)
    else peekSession(paneId, 'notification')
  })
}
