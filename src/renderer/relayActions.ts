import { AGENTS, AGENT_NAMES } from '../shared/agents'
import { agentReady } from '../shared/agentReady'
import { shortId } from '../shared/compare'
import { limitChoices, switchChoices, type AgentAvailability, type AgentChoice } from '../shared/relayChoices'
import {
  hasJoined,
  lastSeenTurn,
  newRelay,
  relayTitle,
  joinedAgents,
  sessionOf,
  withSession,
  withSwitch,
  type RelayRecord
} from '../shared/relay'
import { buildCatchUpText, buildJoinText, countTurns, deliveryOf, estimateTokens, pointerPrompt, type Handover } from '../shared/relayText'
import { itemsAfterTurn, mergeRelayThread, type AgentLogs, type MergedThread } from '../shared/relayThread'
import { sessionState } from '../shared/sessionState'
import { DEFAULT_FONT_SIZE, clampFontSize, type AgentKind, type PaneWorktree } from '../shared/types'
import { closeQuickPick, largeOf, launch, makeTerm, persistWorkspace, refreshAgentTools, refreshBranches, refreshGitChanges, saveSettings } from './actions'
import { api } from './api'
import { interruptAgent, paneViewOf, sendChatMessage } from './chat/chatActions'
import { choiceDialog } from './components/dialogs'
import { relayDialog } from './components/relayDialog'
import { toast } from './components/toast'
import { derivePanes } from './derive'
import { folderOfPane, mapPane, mapTerm, newId, paneById, projectById, store, type PaneState, type TermState } from './state'
import { getTerminal, setTerminalReadOnly } from './terminals'
import { sessionIdOf } from './transcriptActions'
import { logPipEvent } from './pipState'

export interface RelayRequest {
  projectId: string
  agent: AgentKind
  prompt: string
  worktree: boolean
  fullAccess: boolean
}

export type RelayResult = { ok: true } | { ok: false; error: string }

const READY_POLL_MS = 300
const READY_MAX_MS = 30_000
const STOP_POLL_MS = 250
const STOP_MAX_MS = 10_000
const TAIL_ROWS = 30

export const relayRecord = (id: string | undefined): RelayRecord | undefined => (id ? store.state.settings.relays.find((relay) => relay.id === id) : undefined)

export const relayOfPane = (paneId: string): { pane: PaneState; record: RelayRecord } | null => {
  const pane = paneById(store.state, paneId)
  const record = relayRecord(pane?.relay?.id)
  return pane && record ? { pane, record } : null
}

function writeRelays(relays: RelayRecord[]): void {
  store.set((state) => ({ ...state, settings: { ...state.settings, relays } }))
  void saveSettings({ relays })
}

function replaceRelay(next: RelayRecord): void {
  const relays = store.state.settings.relays
  writeRelays(relays.some((relay) => relay.id === next.id) ? relays.map((relay) => (relay.id === next.id ? next : relay)) : [...relays, next])
}

/** Which agents can be started: every one the install check does not say is missing. Unknown counts as installed. */
export function installedAgent(agent: AgentKind): boolean {
  const tool = store.state.agents.report?.tools.find((entry) => entry.agent === agent)
  return tool ? tool.present : true
}

export function availabilityFor(limited: AgentAvailability['limited'] = {}): AgentAvailability {
  return { installed: installedAgent, limited, now: Date.now() }
}

export function openRelayDialog(): void {
  const { settings, focusedId, panes } = store.state
  if (settings.projects.length === 0) {
    toast('Add a project first, then start a relay chat.', 'info')
    return
  }
  if (!store.state.agents.report) void refreshAgentTools(false)
  const focused = panes.find((pane) => pane.id === focusedId)
  void relayDialog({ projects: settings.projects, projectId: focused?.projectId ?? settings.projects[0].id })
}

async function makeWorktree(folder: string): Promise<PaneWorktree | string> {
  const made = await api.worktreeCreate(folder, shortId())
  return made.ok ? { repo: folder, path: made.path, branch: made.branch } : made.error
}

export async function startRelay(request: RelayRequest): Promise<RelayResult> {
  const project = projectById(store.state, request.projectId)
  if (!project) return { ok: false, error: 'That project no longer exists.' }
  const checked = await api.checkFolder(project.folder)
  if (!checked.ok) return { ok: false, error: checked.error ?? 'The project folder is not usable.' }
  let worktree: PaneWorktree | undefined
  if (request.worktree) {
    const made = await makeWorktree(project.folder)
    if (typeof made === 'string') return { ok: false, error: made }
    worktree = made
  }
  const now = Date.now()
  const record = newRelay({ id: newId(), title: relayTitle(request.prompt), projectId: project.id, agent: request.agent, fullAccess: request.fullAccess, now, folder: worktree?.path, worktree })
  const tab: TermState = { ...makeTerm(request.agent, []), prompt: request.prompt, name: record.title, view: 'chat', fullAccess: request.fullAccess }
  const pane: PaneState = {
    id: newId(),
    projectId: project.id,
    tabs: [tab],
    activeTabId: tab.id,
    fontSize: clampFontSize(project.fontSize ?? DEFAULT_FONT_SIZE),
    ...(worktree ? { folder: worktree.path, worktree } : {}),
    relay: { id: record.id, active: request.agent }
  }
  writeRelays([...store.state.settings.relays, record])
  store.set((s) => ({ ...s, largePaneId: largeOf(s), panes: [...s.panes, pane], focusedId: pane.id, maximizedId: s.maximizedId ? pane.id : null, detailsPaneId: null, view: 'grid', quickPickOpen: false, sidebarOverride: null }))
  persistWorkspace()
  void refreshBranches()
  void refreshGitChanges()
  void launch(pane.id, tab.id, false)
  return { ok: true }
}

/** Opens a relay chat's one pane again, resuming every agent that joined; if it is already open, brings it forward. */
export async function reopenRelay(relayId: string): Promise<void> {
  const record = relayRecord(relayId)
  if (!record) return void toast('That relay chat is no longer saved.')
  closeQuickPick()
  const open = store.state.panes.find((pane) => pane.relay?.id === relayId)
  if (open) {
    store.set((state) => ({ ...state, focusedId: open.id, view: 'grid', quickPickOpen: false }))
    return
  }
  const project = projectById(store.state, record.projectId)
  if (!project) return void toast('The project of that relay chat no longer exists.')
  const agents = joinedAgents(record)
  const tabs: TermState[] = []
  for (const agent of agents) tabs.push({ ...makeTerm(agent, tabs, sessionOf(record, agent)), name: record.title, fullAccess: record.fullAccess, view: 'chat', resumeChipAt: Date.now() })
  const active = tabs.find((tab) => tab.agent === record.activeAgent) ?? tabs[0]
  const pane: PaneState = {
    id: newId(),
    projectId: project.id,
    tabs,
    activeTabId: active.id,
    fontSize: clampFontSize(project.fontSize ?? DEFAULT_FONT_SIZE),
    ...(record.worktree ? { folder: record.worktree.path, worktree: record.worktree } : {}),
    relay: { id: record.id, active: record.activeAgent }
  }
  store.set((s) => ({ ...s, largePaneId: largeOf(s), panes: [...s.panes, pane], focusedId: pane.id, maximizedId: s.maximizedId ? pane.id : null, detailsPaneId: null, view: 'grid', quickPickOpen: false, sidebarOverride: null }))
  persistWorkspace()
  for (const tab of tabs) void launch(pane.id, tab.id, true)
}

/** Each joined agent's own log, merged into the one chat. Null when a log cannot be read at all. */
export async function loadRelayThread(paneId: string): Promise<(MergedThread & { earlier: number }) | null> {
  const found = relayOfPane(paneId)
  const folder = found ? folderOfPane(store.state, found.pane) : null
  if (!found || !folder) return null
  const logs: AgentLogs = {}
  let earlier = 0
  for (const agent of new Set(found.record.legs.map((leg) => leg.agent))) {
    const tab = found.pane.tabs.find((candidate) => candidate.agent === agent)
    const sessionId = sessionOf(found.record, agent) ?? (tab ? sessionIdOf(tab) : undefined)
    if (!sessionId) continue
    const result = await api.chat.read({ agent, sessionId, folder }).catch(() => null)
    if (result?.status === 'ok') {
      logs[agent] = result.items
      earlier += result.earlier
    }
  }
  return { ...mergeRelayThread(found.record, logs), earlier }
}

function activeView(paneId: string): ReturnType<typeof derivePanes>[number] | undefined {
  return derivePanes(store.state).find((view) => view.pane.id === paneId)
}

const isWorking = (paneId: string): boolean => {
  const view = activeView(paneId)
  return view ? sessionState({ status: view.status, attention: view.attention }) === 'working' : false
}

export interface Prepared {
  handover: Handover
  to: AgentKind
  turns: number
}

/** What switching to an agent would hand it, without doing anything. */
export async function prepareHandover(paneId: string, to: AgentKind, pending: string | null = null): Promise<Prepared | null> {
  const found = relayOfPane(paneId)
  const thread = await loadRelayThread(paneId)
  if (!found || !thread) return null
  const turns = countTurns(thread.items)
  const project = projectById(store.state, found.pane.projectId)
  if (!hasJoined(found.record, to)) {
    const folder = folderOfPane(store.state, found.pane)
    const files = folder ? ((await api.gitFiles(folder).catch(() => null)) ?? []) : []
    return { to, turns, handover: buildJoinText({ agent: to, project: project?.name ?? '', items: thread.items, files, pending, earlier: thread.earlier }) }
  }
  const seen = lastSeenTurn(found.record, to)
  const missed = itemsAfterTurn(thread.items, seen)
  const others = AGENTS.filter((agent) => agent !== to && missed.some((item) => item.kind !== 'notice' && item.agent === agent))
  return { to, turns, handover: buildCatchUpText({ agent: to, missed, others, firstTurn: seen + 1, pending }) }
}

/** The agent menu's right-hand lines and states, from what the chat holds right now. */
export async function menuChoices(paneId: string): Promise<AgentChoice[]> {
  const found = relayOfPane(paneId)
  const thread = await loadRelayThread(paneId)
  if (!found || !thread) return []
  const joinTokens = estimateTokens(buildJoinText({ agent: found.record.activeAgent, project: '', items: thread.items }).text)
  return switchChoices({ relay: found.record, turns: countTurns(thread.items), joinTokens, availability: availabilityFor(thread.limited) })
}

/** The other agents a limit card offers, in a relay or not: every installed one, those at their own limit marked. */
export async function limitOffers(paneId: string, current: AgentKind): Promise<AgentChoice[]> {
  const thread = relayOfPane(paneId) ? await loadRelayThread(paneId) : null
  return limitChoices(current, availabilityFor(thread?.limited ?? {}))
}

function deliverWhenReady(tabId: string, agent: AgentKind, text: string): void {
  let waited = 0
  const timer = window.setInterval(() => {
    const tab = store.state.panes.flatMap((pane) => pane.tabs).find((candidate) => candidate.id === tabId)
    waited += READY_POLL_MS
    if (!tab || tab.status === 'exited') return window.clearInterval(timer)
    const terminal = getTerminal(tabId)
    if (tab.status === 'running' && terminal && agentReady(terminal.tailText(TAIL_ROWS))) {
      window.clearInterval(timer)
      sendChatMessage(tabId, agent, text)
    } else if (waited >= READY_MAX_MS) {
      window.clearInterval(timer)
      toast(`${AGENT_NAMES[agent]} did not get the chat. Open its terminal and tell it to read the file named in the relay message.`)
    }
  }, READY_POLL_MS)
}

async function promptFor(relay: RelayRecord, prepared: Prepared): Promise<string | null> {
  if (deliveryOf(prepared.handover) === 'inline') return prepared.handover.text
  const saved = await api.writeRelayText({ relayId: relay.id, agent: prepared.to, kind: prepared.handover.join.kind === 'first' ? 'first' : 'return', text: prepared.handover.text })
  if (saved.status === 'saved') return pointerPrompt(prepared.handover.join, saved.path)
  toast(`Could not hand the chat to ${AGENT_NAMES[prepared.to]}: ${saved.message}`)
  return null
}

const waiting = new Map<string, { to: AgentKind; pending: string | null }>()
const switching = new Set<string>()

export const pendingSwitch = (paneId: string): AgentKind | null => waiting.get(paneId)?.to ?? null

export function cancelPendingSwitch(paneId: string): void {
  if (waiting.delete(paneId)) store.set((state) => ({ ...state }))
}

async function stopActive(paneId: string): Promise<boolean> {
  const view = activeView(paneId)
  if (!view) return false
  interruptAgent(view.primaryTabId)
  for (let waited = 0; waited < STOP_MAX_MS; waited += STOP_POLL_MS) {
    await new Promise((resolve) => window.setTimeout(resolve, STOP_POLL_MS))
    if (!isWorking(paneId)) return true
  }
  return false
}

/** Does the switch: the chat is handed over, the pane's active agent changes and the new agent's terminal is shown. */
async function performSwitch(paneId: string, to: AgentKind, pending: string | null): Promise<void> {
  const start = relayOfPane(paneId)
  if (!start || start.record.activeAgent === to) return
  if (switching.has(paneId)) return toast('A switch is already under way in this chat.', 'info')
  switching.add(paneId)
  try {
    await switchNow(paneId, to, pending, start.record.activeAgent)
    const after = relayOfPane(paneId)
    if (after?.record.activeAgent === to) logPipEvent({ type: 'handover', at: Date.now(), name: after.record.title, to: AGENT_NAMES[to] })
  } finally {
    switching.delete(paneId)
  }
}

async function switchNow(paneId: string, to: AgentKind, pending: string | null, from: AgentKind): Promise<void> {
  const prepared = await prepareHandover(paneId, to, pending)
  if (!prepared) return toast('The chat could not be read, so it was not handed over.')
  const before = relayOfPane(paneId)
  if (!before) return
  const text = await promptFor(before.record, prepared)
  if (text === null) return
  const found = relayOfPane(paneId)
  if (!found || found.record.activeAgent !== from) return toast('The chat changed while it was being handed over, so it was not switched. Try again.', 'info')
  const next = withSwitch(found.record, to, prepared.handover.join, prepared.turns, Date.now())
  const existing = found.pane.tabs.find((tab) => tab.agent === to)
  const current = activeView(paneId)
  const view = current ? paneViewOf(current) : 'chat'
  const tab: TermState = existing ?? { ...makeTerm(to, found.pane.tabs), name: found.record.title, fullAccess: found.record.fullAccess, prompt: text, view }
  const relaunch = existing !== undefined && existing.status === 'exited'
  store.set((state) =>
    mapPane(state, paneId, (pane) => ({
      ...pane,
      tabs: existing ? pane.tabs.map((candidate) => (candidate.id === tab.id ? { ...candidate, view, ...(relaunch ? { status: 'starting' as const, exitCode: undefined, retried: false, sessionId: sessionOf(next, to) ?? candidate.sessionId, prompt: text } : {}) } : candidate)) : [...pane.tabs, tab],
      activeTabId: tab.id,
      relay: { id: next.id, active: to }
    }))
  )
  replaceRelay(next)
  persistWorkspace()
  if (!existing) void launch(paneId, tab.id, false)
  else if (relaunch) void launch(paneId, tab.id, true)
  else deliverWhenReady(tab.id, to, text)
}

export type SwitchOptions = { pending?: string | null }

/** Switches a relay's active agent. If the active agent is mid-turn, asks whether to stop it, wait for it or cancel. */
export async function switchRelay(paneId: string, to: AgentKind, options: SwitchOptions = {}): Promise<void> {
  const found = relayOfPane(paneId)
  if (!found || found.record.activeAgent === to) return
  cancelPendingSwitch(paneId)
  const pending = options.pending ?? null
  if (isWorking(paneId)) {
    const from = AGENT_NAMES[found.record.activeAgent]
    const choice = await choiceDialog<'stop' | 'wait'>({
      title: `${from} is working`,
      body: `Switching now would put two agents in the same folder. Stop ${from}, or let it finish its turn first.`,
      choices: [
        { label: `Stop ${from} and switch to ${AGENT_NAMES[to]}`, value: 'stop', kind: 'primary' },
        { label: `Switch when ${from} finishes`, value: 'wait' }
      ]
    })
    if (choice === null) return
    if (choice === 'wait') {
      waiting.set(paneId, { to, pending })
      toast(`Will switch to ${AGENT_NAMES[to]} when ${from} finishes.`, 'info')
      store.set((state) => ({ ...state }))
      return
    }
    if (!relayOfPane(paneId)) return
    if (!(await stopActive(paneId))) return toast(`${from} did not stop. Stop it in its terminal, then switch.`)
  }
  await performSwitch(paneId, to, pending)
}

/** The terminal tab of an agent that is not active offers this: the same as picking the agent in the header menu. */
export const makeActive = (paneId: string, agent: AgentKind): Promise<void> => switchRelay(paneId, agent)

/** Records the CLI session each agent of a relay runs in, as soon as the app learns it. */
function syncSessions(): void {
  for (const pane of store.state.panes) {
    let record = relayRecord(pane.relay?.id)
    if (!record) continue
    const before = record
    for (const tab of pane.tabs) {
      if (tab.agent === 'shell') continue
      const id = sessionIdOf(tab)
      if (id) record = withSession(record, tab.agent, id)
    }
    if (record !== before) replaceRelay(record)
  }
}

const marked = new Set<string>()

function syncReadOnly(): void {
  const wanted = new Set<string>()
  for (const pane of store.state.panes) {
    if (!pane.relay) continue
    for (const tab of pane.tabs) if (tab.agent !== 'shell' && tab.agent !== pane.relay.active) wanted.add(tab.id)
  }
  for (const id of wanted) setTerminalReadOnly(id, true)
  for (const id of marked) if (!wanted.has(id)) setTerminalReadOnly(id, false)
  marked.clear()
  for (const id of wanted) marked.add(id)
}

function runWaiting(): void {
  if (waiting.size === 0) return
  for (const [paneId, wish] of [...waiting]) {
    const found = relayOfPane(paneId)
    if (!found) {
      waiting.delete(paneId)
      continue
    }
    const view = activeView(paneId)
    if (!view || sessionState({ status: view.status, attention: view.attention }) === 'working' || view.attention === 'needs') continue
    waiting.delete(paneId)
    void performSwitch(paneId, wish.to, wish.pending)
  }
}

let installed = false

/** Keeps the relays' sessions, read-only terminals and waiting switches up to date as the app changes. */
export function installRelay(): void {
  if (installed) return
  installed = true
  store.subscribe(() => {
    syncSessions()
    syncReadOnly()
    runWaiting()
  })
}

