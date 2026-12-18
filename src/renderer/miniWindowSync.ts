import { inventoryAgent } from '../shared/chatInventory'
import { miniPipMood, trayPipState } from '../shared/miniPip'
import { isAgent } from '../shared/agents'
import { createMiniSnapshotGate, miniSession, miniStateOf, orderMiniSessions, type MiniAction, type MiniSnapshot, type MiniPlanRequest } from '../shared/miniWindow'
import { activeMoment, clockStart, elapsedSince, stepDoneMemory, type DoneMemory, type MiniLogRead } from '../shared/miniDetail'
import type { MiniWindowSettings } from '../shared/appearance'
import type { AgentKind } from '../shared/types'
import { hideMiniSession, reconcileMiniHidden, splitMiniHidden } from '../shared/miniHidden'
import { miniStartRefusal, orderMiniProjects, startAgents, type MiniStartOptions } from '../shared/miniStart'
import { detectPermissionPrompt } from '../shared/permissionPrompt'
import { formatTimeInState, stepStateClock, type StateClock } from '../shared/sessionState'
import { api } from './api'
import { answerPermission, focusPane, openQuickPick, permissionTail, saveSettings, setSessionInfo, showView, startPromptSession } from './actions'
import { sendToSession } from './sendToSession'
import { installedAgent, relayOfPane, switchRelay } from './relayActions'
import { openReviewInFiles } from './files/filesActions'
import { derivePanes, primaryTab } from './derive'
import { sessionNote } from './sessionNotes'
import { prLineFor } from './prWatch'
import { store, folderOfPane } from './state'
import { sessionIdOf } from './transcriptActions'
import { toast } from './components/toast'
import { pipSnapshot } from './pipState'
import { effectivePalette } from '../shared/pip'

export function setMiniWindow(patch: Partial<MiniWindowSettings>): void {
  const miniWindow = { ...store.state.settings.miniWindow, ...patch }
  store.patch({ settings: { ...store.state.settings, miniWindow } })
  void saveSettings({ miniWindow })
}

export const toggleMiniWindow = (): void => api.miniWindow.toggle()

function act(action: MiniAction): void {
  if (action.kind === 'fold') setMiniWindow({ folded: !store.state.settings.miniWindow.folded })
  else if (action.kind === 'compact') setMiniWindow({ compact: !store.state.settings.miniWindow.compact })
  else if (action.kind === 'idle') setMiniWindow({ idleOpen: !store.state.settings.miniWindow.idleOpen })
  else if (action.kind === 'switch') switchAgent(action.paneId, action.agent)
  else if (action.kind === 'sound') setSessionInfo({ sound: !store.state.settings.sessionInfo.sound })
  else if (action.kind === 'new') { showView('grid'); openQuickPick() }
  else if (action.kind === 'open') { showView('grid'); focusPane(action.paneId) }
  else if (action.kind === 'review') review(action.paneId)
  else if (action.kind === 'send') send(action.paneId, action.text)
  else if (action.kind === 'hide') hide(action.paneId)
  else if (action.kind === 'unhide') setMiniWindow({ hidden: [] })
  else if (action.kind === 'start') void start(action)
  else if (action.kind === 'answer') {
    // A stale card must never approve a different command that replaced its prompt.
    const tail = permissionTail(action.paneId)
    if (tail.slice(-12000) !== action.prompt || !detectPermissionPrompt(tail) || !answerPermission(action.paneId, action.allow)) {
      toast('That request changed. Open the session to review it.')
    }
  }
}

/** Relay chats only: hands the chat to another installed agent through the same switch the chat header uses. */
function switchAgent(paneId: string, agent: AgentKind): void {
  const found = relayOfPane(paneId)
  if (!found || !isAgent(agent) || found.record.activeAgent === agent || !installedAgent(agent)) { toast('That chat cannot switch right now.'); return }
  void switchRelay(paneId, agent)
}

export function startOptions(): MiniStartOptions {
  const { settings, agents } = store.state
  return {
    projects: orderMiniProjects(settings.projects, settings.recentProjectIds),
    agents: startAgents(agents.report?.tools ?? null)
  }
}

/** Starts a session without moving the main window or its focus. The request is checked here, where the projects live. */
async function start(action: Extract<MiniAction, { kind: 'start' }>): Promise<void> {
  const request = { projectId: action.projectId, agent: action.agent, text: action.text.trim() }
  const refusal = miniStartRefusal(request, startOptions())
  if (refusal) { toast(refusal); return }
  const paneId = await startPromptSession(request.projectId, request.agent, request.text)
  if (!paneId) { toast('Could not start that session.'); return }
  const recent = [request.projectId, ...store.state.settings.recentProjectIds.filter(id => id !== request.projectId)].slice(0, 5)
  store.patch({ settings: { ...store.state.settings, recentProjectIds: recent } })
  void saveSettings({ recentProjectIds: recent })
}

/** Takes a session off the Mini list only. The session keeps running and stays in Dawsha. */
function hide(paneId: string): void {
  const view = derivePanes(store.state).find(candidate => candidate.pane.id === paneId)
  if (!view) return
  const sessionId = sessionIdOf(primaryTab(view.pane)) ?? ''
  setMiniWindow({ hidden: hideMiniSession(store.state.settings.miniWindow.hidden, { paneId, sessionId }) })
}

function review(paneId: string): void {
  const pane = store.state.panes.find(candidate => candidate.id === paneId)
  const folder = pane ? folderOfPane(store.state, pane) : null
  if (pane && folder) openReviewInFiles({ projectId: pane.projectId, folder })
  else toast('That session is gone.')
}

/** The same send path as the chat box, refused for shells and when the session is gone, has exited, shows a menu or waits for an answer. */
function send(paneId: string, text: string): void {
  const refusal = sendToSession(paneId, text)
  if (refusal) toast(refusal)
}

/** A single bounded publisher, including plans for sessions whose Chat view is not on screen. */
export function installMiniWindowSync(): void {
  let gate = createMiniSnapshotGate()
  let logs: Record<string, MiniLogRead> = {}
  const done = new Map<string, DoneMemory>()
  // The Mini card's own clock, on the state the card shows. A pane's clock follows the sidebar's state, which can differ while a request waits.
  const clocks = new Map<string, StateClock>()
  let reading = false
  let planReadAt = -Infinity
  let generation = 0
  let visible = false
  let lastActiveAt = Date.now()
  let themeKey = ''
  let theme: Record<string, string> = {}
  const tick = (): void => {
    const state = store.state
    // Nothing to do while the Mini window is closed, so Classic pays nothing for it.
    if (!state.ready || !visible) return
    const views = derivePanes(state).filter(view => !view.snoozed)
    const requests: MiniPlanRequest[] = []
    const sessionIds = new Map<string, string>()
    const sessions = views.map(view => {
      const id = view.pane.id
      const tab = primaryTab(view.pane)
      const sessionId = sessionIdOf(tab)
      sessionIds.set(id, sessionId ?? '')
      const folder = folderOfPane(state, view.pane)
      if (visible && sessionId && folder && inventoryAgent(view.agent)) {
        requests.push({ paneId: id, agent: view.agent, sessionId, folder })
      }
      const note = sessionNote(id)
      const tail = permissionTail(id)
      const planNote = /^(\d+) of (\d+)$/.exec(note.plan)
      const shape = { status: view.status, attention: view.attention, tail }
      const shown = miniStateOf(shape).state
      const clock = stepStateClock(clocks.get(id), shown, state.now)
      clocks.set(id, clock)
      const memory = stepDoneMemory(done.get(id), shown, state.now)
      done.set(id, memory)
      const since = clockStart(shown, clock.since, memory)
      const log = logs[id]
      return miniSession({
        paneId: id, agent: view.agent, title: view.title,
        project: view.project?.name ?? '', status: view.status, attention: view.attention,
        tail, recap: note.recap, tool: note.tool, idleFor: formatTimeInState(state.now - clock.since),
        changed: view.info.changes?.files ?? null, todos: log?.todos ?? [],
        elapsed: elapsedSince(since, state.now), asked: log?.asked ?? '', reply: log?.reply ?? [],
        changes: view.info.changes, context: view.info.contextPercent, costUsd: view.info.costUsd,
        moment: activeMoment(memory, state.now), pr: prLineFor(id), unread: view.unread,
        relay: view.pane.relay ? { active: view.pane.relay.active, others: startOptions().agents.filter(agent => agent !== view.pane.relay!.active) } : null,
        plan: view.snapshot?.plan ? { ...view.snapshot.plan, current: view.snapshot.plan.title ?? '' }
          : planNote ? { done: Number(planNote[1]), total: Number(planNote[2]), current: note.planNow } : null
      })
    })
    const listed = views.map(view => ({ paneId: view.pane.id, sessionId: sessionIds.get(view.pane.id) ?? '', state: sessions.find(s => s.paneId === view.pane.id)?.state ?? 'idle' }))
    const hidden = state.settings.miniWindow.hidden
    const kept = reconcileMiniHidden(hidden, listed)
    if (kept.length !== hidden.length) setMiniWindow({ hidden: kept })
    const shownIds = new Set(splitMiniHidden(kept, listed).shown.map(session => session.paneId))
    for (const id of done.keys()) if (!views.some(view => view.pane.id === id)) { done.delete(id); clocks.delete(id) }
    if (visible && !reading && Date.now() - planReadAt >= 1000) {
      reading = true
      planReadAt = Date.now()
      const current = generation
      void api.miniWindow.plans(requests).then(result => { if (visible && current === generation) logs = result })
        .catch(() => undefined).finally(() => { reading = false })
    }
    const root = document.documentElement
    const key = JSON.stringify([state.settings.theme, state.settings.appearance, root.style.cssText, root.dataset.kind])
    if (key !== themeKey) {
      themeKey = key
      const css = getComputedStyle(root)
      theme = Object.fromEntries(Array.from(css).filter(name => name.startsWith('--')).map(name => [name, css.getPropertyValue(name).trim()]))
    }
    const shown = orderMiniSessions(sessions.filter(session => shownIds.has(session.paneId)))
    const now = Date.now()
    if (shown.some(session => session.state === 'working' || session.state === 'needs')) lastActiveAt = now
    const companion = state.settings.companion
    const pip = companion.enabled ? { palette: effectivePalette(companion, document.documentElement.dataset.accent), accessory: companion.accessory, mood: companion.reacts ? pipSnapshot(state, now).mood : miniPipMood(shown, lastActiveAt, now, false) } : null
    const { compact, idleOpen } = state.settings.miniWindow
    const snapshot: MiniSnapshot = { sessions: shown, compact, idleOpen, pip, hiddenCount: sessions.length - shownIds.size, folded: state.settings.miniWindow.folded, sound: state.settings.sessionInfo.sound, start: startOptions(), theme, kind: root.dataset.kind ?? 'dark' }
    if (gate.take(snapshot, Date.now())) api.miniWindow.publish(snapshot)
  }
  // Pip's face in the tray icon needs no open Mini window, so it has its own light loop over the panes.
  let trayKey = ''
  const trayTick = (): void => {
    const state = store.state
    if (!state.ready) return
    const companion = state.settings.companion
    const views = derivePanes(state).filter(view => view.agent !== 'shell' && !view.snoozed)
    const tray = companion.enabled ? { state: trayPipState(views.filter(view => view.attention === 'needs').length, views.filter(view => view.status === 'busy').length), palette: effectivePalette(companion, document.documentElement.dataset.accent) } : null
    const key = JSON.stringify(tray)
    if (key === trayKey) return
    trayKey = key
    api.miniWindow.pip(tray)
  }
  window.setInterval(trayTick, 1000)
  api.miniWindow.onAction(act)
  api.miniWindow.onVisibility(value => {
    visible = value
    generation += 1
    planReadAt = -Infinity
    if (value) gate = createMiniSnapshotGate()
    tick()
  })
  api.miniWindow.onBounds(bounds => store.patch({ settings: { ...store.state.settings, miniWindow: { ...store.state.settings.miniWindow, bounds } } }))
  window.setInterval(tick, 250)
  tick()
}
