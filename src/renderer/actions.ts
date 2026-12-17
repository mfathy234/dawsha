import { matchSignature, restoreResumeFlags, workspaceSessionFor } from '../shared/sessionRestore'
import type { InventoryDensity } from '../shared/sidePanel'
import { noteInitialPrompt, writeSessionInput } from './promptInput'
import type { SidebarSort } from '../shared/sidebarModel'
import { canDropProject, canMoveProject, moveFromDisplay, moveProject, moveProjectTo, reorderFromDisplay, seedOrder, setProjectPinned, type MoveDirection } from '../shared/projectOrder'
import {
  DEFAULT_FONT_SIZE,
  clampFontSize,
  type BackgroundImage,
  type AgentKind,
  type CodexSession,
  type Project,
  type RemoteSessionStarted,
  type QuickOpenKind,
  type ResumeSession,
  type SavedPane,
  type SessionInfoSettings,
  type GridSplits,
  type StatusInfo,
  type Settings,
  type KeptSession,
  type PaneWorktree,
  type TabAgent
} from '../shared/types'
import { agentOf, AGENT_NAMES } from '../shared/agents'
import { folderName } from '../shared/cli'
import {
  NODE_NOTE,
  claudeNativeLocation,
  joinCommands,
  nodeProblem,
  planFor,
  taskOutcome,
  toolCommand,
  type TaskPlan,
  type ToolReport
} from '../shared/agentTools'
import { decideWhatsNew, effectiveLastSeen, entriesUpTo } from '../shared/changelog'
import { showUpdatePill, type UpdateState } from '../shared/updates'
import { snapshotWorkspace } from '../shared/layouts'
import { canMakeLarge, paneUnitIds, resolveLargePane } from '../shared/gridStyle'
import { moveById, moveItem } from '../shared/reorder'
import { clampMoveIndex, setStarred as setStarredPanes, starredFirst } from '../shared/starred'
import { CHANGELOG_ENTRIES } from './changelog'
import { forgetOutput } from './ptyActivity'
import { leaveBoard, setSessionsLayout } from './sessionsLayout'
import type { OpsSnapshot } from '../shared/opsFeed'
import type { AgentPreset } from '../shared/quickPick'
import { defaultHighlightRules, describeRules, sameRules, type HighlightSettings } from '../shared/highlights'
import { sanitizeRecordings, type RecordingSettings } from '../shared/recordings'
import { api } from './api'
import { openChangesDialog, type ChangesOptions } from './components/changesDialog'
import { recordApproval } from './timelineLog'
import { confirmDialog } from './components/dialogs'
import { toast } from './components/toast'
import { closedSessionsFor, insertKept, keptSessionKey, REOPEN_CONFIRM_OVER, renameKept, sameKept, tagKept } from '../shared/keptSessions'
import { cleanSessionName, type SessionTag } from '../shared/sessionTags'
import type { ChatView } from '../shared/chatLog'
import { derivePanes, matchAll, primaryTab, sessionIdOf, workFolderOfPane } from './derive'
import { nextFrame } from './dom'
import { sharedZoomState } from './sharedZoom'
import {
  AGENTS_PROJECT_ID,
  mapPane,
  mapTerm,
  newId,
  paneById,
  projectById,
  store,
  type AppState,
  type PaneState,
  type TermState
} from './state'
import { nextAttentionPane } from '../shared/attention'
import { shouldRelaunchPlain } from '../shared/resumeFallback'
import { sessionDisplayName } from '../shared/sessionMatch'
import { applyTheme } from './themeManager'
import { disposeTerminal, getTerminal } from './terminals'
import { detectPermissionPrompt } from '../shared/permissionPrompt'
import { closeCopy, confirmsClose } from '../shared/closeConfirm'
import { guardPaneFolder } from './restoreFolder'

const PERMISSION_TAIL_ROWS = 24

const PERSIST_DELAY_MS = 300
let persistTimer: number | undefined
let persistPending = false

function nextLabel(tabs: TermState[], agent: TabAgent): string {
  const labels = new Set(tabs.map((t) => t.label))
  const base = agent
  if (!labels.has(base)) return base
  let index = 2
  while (labels.has(`${base} ${index}`)) index += 1
  return `${base} ${index}`
}

function uniqueLabel(tabs: TermState[], base: string): string {
  const labels = new Set(tabs.map((t) => t.label))
  let candidate = base
  let index = 2
  while (labels.has(candidate)) {
    candidate = `${base} ${index}`
    index += 1
  }
  return candidate
}

export function makeTerm(agent: TabAgent, existing: TermState[], sessionId?: string, label?: string): TermState {
  return {
    id: newId(),
    agent,
    sessionId,
    label: label ? uniqueLabel(existing, label) : nextLabel(existing, agent),
    startedAt: Date.now(),
    status: 'starting'
  }
}

export function saveSettings(patch: Partial<Settings>): Promise<void> {
  return api.updateSettings(patch).then(
    () => undefined,
    (error: unknown) => toast((error as Error).message || 'Could not save settings.')
  )
}

/** The large pane in Calm focus, resolved against the panes that exist right now. */
export function largeOf(state: AppState): string | null {
  return resolveLargePane(state.panes.map((pane) => pane.id), state.focusedId, state.largePaneId, state.settings.focusMovesSelected)
}

function saveWorkspace(): Promise<void> {
  const { panes, focusedId, splits } = store.state
  const sessionFor = workspaceSessionFor(matchAll(store.state))
  return saveSettings({ workspace: snapshotWorkspace(panes, focusedId, { splits, largeId: largeOf(store.state), maximizedId: store.state.maximizedId, sessionFor }) })
}

export function persistWorkspace(): void {
  window.clearTimeout(persistTimer)
  persistPending = true
  persistTimer = window.setTimeout(() => {
    persistPending = false
    void saveWorkspace()
  }, PERSIST_DELAY_MS)
}

export async function flushWorkspace(): Promise<void> {
  if (!persistPending) return
  window.clearTimeout(persistTimer)
  persistPending = false
  await saveWorkspace()
}

// Remember the repo as it is when a session starts, so Changes can show only what changed since.
async function recordBaseline(termId: string, cwd: string): Promise<void> {
  const result = await api.gitBaseline(cwd).catch(() => null)
  if (!result?.ok) return
  store.set((s) => mapTerm(s, termId, (t) => (t.baseline ? t : { ...t, baseline: result.baseline })))
  persistWorkspace()
}

export async function launch(paneId: string, termId: string, resume: boolean): Promise<void> {
  if (!await guardPaneFolder(paneId)) return
  await nextFrame()
  await nextFrame()
  const state = store.state
  const pane = paneById(state, paneId)
  const project = pane ? projectById(state, pane.projectId) : undefined
  const term = pane?.tabs.find((t) => t.id === termId)
  if (!pane || !project || !term) return
  const view = getTerminal(termId)
  view?.fitNow()
  const startedAt = Date.now()
  const cwd = pane.folder ?? project.folder
  if (!term.baseline) void recordBaseline(termId, cwd)
  const result = await api.spawn({
    id: termId,
    paneId,
    projectId: project.id,
    agent: term.agent,
    cwd,
    resume,
    sessionId: term.sessionId,
    command: term.command,
    prompt: term.prompt,
    title: term.titleHint,
    fullAccess: term.agent !== 'shell' && (term.fullAccess ?? state.settings.fullAccess[term.agent]),
    cols: view?.cols ?? 120,
    rows: view?.rows ?? 30
  })
  if (result.ok) {
    store.set((s) =>
      mapTerm(s, termId, (t) => ({ ...t, status: 'running', pid: result.pid, startedAt, resumed: resume, prompt: undefined }))
    )
    if (term.prompt) void noteInitialPrompt(termId)
    return
  }
  view?.writeLine(`\x1b[31m${result.error}\x1b[0m`)
  store.set((s) => mapTerm(s, termId, (t) => ({ ...t, status: 'exited', pid: undefined })))
  toast(result.error)
}

export function handleTerminalExit(termId: string, exitCode: number): void {
  const pane = store.state.panes.find((p) => p.tabs.some((t) => t.id === termId))
  const tab = pane?.tabs.find((t) => t.id === termId)
  if (!pane || !tab) return
  if (tab.task) {
    getTerminal(termId)?.writeLine(`[2m[process exited with code ${exitCode}][0m`)
    store.set((s) => mapTerm(s, termId, (t) => ({ ...t, status: 'exited', exitCode })))
    void finishAgentTask(tab, exitCode)
    return
  }
  const relaunch = shouldRelaunchPlain({
    agent: tab.agent,
    resumed: tab.resumed === true,
    alreadyRetried: tab.retried === true,
    runtimeMs: Date.now() - tab.startedAt,
    exitCode,
    output: getTerminal(termId)?.bufferText() ?? ''
  })
  if (relaunch) {
    getTerminal(termId)?.writeLine('\x1b[2m--- no earlier session, starting a new one ---\x1b[0m')
    store.set((s) =>
      mapTerm(s, termId, (t) => ({ ...t, status: 'starting', exitCode: undefined, retried: true, sessionId: undefined }))
    )
    void launch(pane.id, termId, false)
    return
  }
  getTerminal(termId)?.writeLine(`\x1b[2m[process exited with code ${exitCode}]\x1b[0m`)
  store.set((s) => mapTerm(s, termId, (t) => ({ ...t, status: 'exited', exitCode })))
}

export async function startSession(
  projectId: string,
  agent?: TabAgent,
  resumeId?: string,
  chip = false,
  titleHint?: string,
  kept?: Pick<KeptSession, 'tag' | 'renamed'>,
  prompt?: string,
  view?: ChatView
): Promise<number> {
  return (await openSession(projectId, agent, resumeId, chip, titleHint, kept, undefined, prompt, view))?.number ?? 0
}

export interface PresetStart {
  projectId: string
  agent: TabAgent
  /** The worktree folder the session works in, when the preset made one. */
  worktree?: PaneWorktree
  prompt: string
  view?: ChatView
}

/** Opens a preset's session. Agents take the first prompt as their start argument; a shell has it typed once it is up. */
export async function startPresetSession(start: PresetStart): Promise<string | null> {
  const prompt = start.prompt.trim() === '' ? undefined : start.prompt
  const typed = start.agent === 'shell' && prompt ? `${prompt}
` : undefined
  const opened = await openSession(start.projectId, start.agent, undefined, false, undefined, undefined, start.worktree?.path, start.agent === 'shell' ? undefined : prompt, start.view, { typed, worktree: start.worktree })
  return opened?.paneId ?? null
}

/** Starts an agent on a prompt without taking over the screen or the focus; returns the new pane's id. */
export async function startPromptSession(projectId: string, agent: AgentKind, prompt: string, folder?: string): Promise<string | null> {
  return (await openSession(projectId, agent, undefined, false, undefined, undefined, folder, prompt, undefined, { quiet: true }))?.paneId ?? null
}

/** Starts a session in a given checkout of the project (its own folder when none) and returns the new pane's id. */
export async function startSessionIn(projectId: string, folder?: string): Promise<string | null> {
  return (await openSession(projectId, undefined, undefined, false, undefined, undefined, folder))?.paneId ?? null
}

async function openSession(
  projectId: string,
  agent?: TabAgent,
  resumeId?: string,
  chip = false,
  titleHint?: string,
  kept?: Pick<KeptSession, 'tag' | 'renamed'>,
  folder?: string,
  prompt?: string,
  view?: ChatView,
  extra: { typed?: string; worktree?: PaneWorktree; quiet?: boolean } = {}
): Promise<{ number: number; paneId: string } | null> {
  const project = projectById(store.state, projectId)
  if (!project) return null
  const tab: TermState = {
    ...makeTerm(agent ?? agentOf(project), [], resumeId),
    titleHint,
    name: kept?.renamed ? titleHint : undefined,
    tag: kept?.tag,
    prompt: prompt && prompt.trim() !== '' ? prompt : undefined,
    resumeChipAt: chip ? Date.now() : undefined,
    view
  }
  const pane: PaneState = {
    id: newId(),
    projectId,
    tabs: [tab],
    activeTabId: tab.id,
    ...(folder ? { folder } : {}),
    ...(extra.worktree ? { worktree: extra.worktree } : {}),
    fontSize: clampFontSize(project.fontSize ?? DEFAULT_FONT_SIZE)
  }
  store.set((s) => ({
    ...s,
    largePaneId: largeOf(s), panes: [...s.panes, pane],
    focusedId: extra.quiet ? s.focusedId : pane.id,
    maximizedId: extra.quiet || !s.maximizedId ? s.maximizedId : pane.id,
    view: extra.quiet ? s.view : 'grid',
    quickPickOpen: false,
    sidebarOverride: null
  }))
  persistWorkspace()
  void refreshBranches()
  void refreshGitChanges()
  const number = store.state.panes.findIndex((p) => p.id === pane.id) + 1
  const launched = launch(pane.id, tab.id, resumeId !== undefined)
  if (extra.typed) void launched.then(() => writeSessionInput(tab.id, extra.typed ?? ''))
  return { number, paneId: pane.id }
}

export function attachRemoteSession(session: RemoteSessionStarted): void {
  if (!session || typeof session.id !== 'string' || typeof session.projectId !== 'string' || !['claude', 'codex'].includes(session.agent)) return
  const existingPane = store.state.panes.find((pane) => pane.tabs.some((tab) => tab.id === session.id))
  if (existingPane) return
  const project = projectById(store.state, session.projectId)
  if (!project) return
  const tab: TermState = { ...makeTerm(session.agent, []), id: session.id, sessionId: session.sessionId, resumed: session.sessionId !== undefined, status: 'running', pid: session.pid, startedAt: Date.now() }
  const pane: PaneState = {
    id: newId(),
    projectId: project.id,
    tabs: [tab],
    activeTabId: tab.id,
    fontSize: clampFontSize(project.fontSize ?? DEFAULT_FONT_SIZE)
  }
  store.set((state) => ({ ...state, largePaneId: largeOf(state), panes: [...state.panes, pane], focusedId: pane.id, view: 'grid', sidebarOverride: null }))
  persistWorkspace()
  void refreshBranches()
  void refreshGitChanges()
}

export async function addTab(paneId: string, agent: TabAgent, input?: string): Promise<void> {
  const pane = paneById(store.state, paneId)
  if (!pane) return
  const tab = makeTerm(agent, pane.tabs)
  store.set((s) => mapPane(s, paneId, (p) => ({ ...p, tabs: [...p.tabs, tab], activeTabId: tab.id })))
  persistWorkspace()
  await launch(paneId, tab.id, false)
  if (input) writeSessionInput(tab.id, input)
}

function paneFolder(paneId: string): string | null {
  const pane = paneById(store.state, paneId)
  return pane ? workFolderOfPane(store.state, pane) : null
}

export async function openPaneFolder(paneId: string, kind: QuickOpenKind): Promise<void> {
  const folder = paneFolder(paneId)
  if (folder) await api.quickOpen(kind, folder)
}

export async function showPaneDiff(paneId: string): Promise<void> {
  await addTab(paneId, 'shell', 'git diff\r')
}

export async function paneSolution(paneId: string): Promise<string | null> {
  const folder = paneFolder(paneId)
  return folder ? api.findSolution(folder) : null
}

export function paneHasRepo(paneId: string): boolean {
  const folder = paneFolder(paneId)
  return folder !== null && store.state.gitChanges[folder] != null
}

/** Opens the Changes dialog; focusPath (absolute, or relative to the pane folder) picks the file shown first. */
export async function openChanges(paneId: string, focusPath?: string, options: Pick<ChangesOptions, 'scope' | 'focusEditedAt' | 'mode'> = {}): Promise<void> {
  const folder = paneFolder(paneId)
  const view = derivePanes(store.state).find((v) => v.pane.id === paneId)
  if (!folder || !view) return
  if (!paneHasRepo(paneId)) {
    toast('This pane folder is not a git repository.')
    return
  }
  const pane = paneById(store.state, paneId)
  const tab = pane?.tabs.find((t) => t.id === pane.activeTabId)
  await openChangesDialog({
    folder,
    title: view.title,
    baseline: tab?.baseline,
    sessionTitle: tab?.agent === 'shell' ? undefined : view.title,
    focusPath,
    scope: options.scope,
    focusEditedAt: options.focusEditedAt,
    mode: options.mode,
    onChanged: () => void refreshGitChanges()
  })
  void refreshGitChanges()
}

export function setActiveTab(paneId: string, termId: string): void {
  store.set((s) => mapPane({ ...s, focusedId: paneId }, paneId, (p) => ({ ...p, activeTabId: termId })))
  persistWorkspace()
}

export function cycleActiveTab(delta: number): void {
  const { focusedId, panes } = store.state
  const pane = panes.find((item) => item.id === focusedId)
  if (!pane || pane.tabs.length < 2) return
  const index = pane.tabs.findIndex((tab) => tab.id === pane.activeTabId)
  setActiveTab(pane.id, pane.tabs[(index + delta + pane.tabs.length) % pane.tabs.length].id)
}

export async function restartTab(paneId: string, termId: string): Promise<void> {
  const pane = paneById(store.state, paneId)
  const tab = pane?.tabs.find((t) => t.id === termId)
  if (!pane || !tab) return
  getTerminal(termId)?.writeLine('\x1b[2m--- restarted ---\x1b[0m')
  store.set((s) => mapTerm(s, termId, (t) => ({ ...t, status: 'starting', exitCode: undefined, retried: false })))
  await launch(paneId, termId, canResume(tab))
}

export function canResume(tab: TermState): boolean {
  return tab.agent === 'claude' || ((tab.agent === 'codex' || tab.agent === 'agy') && Boolean(tab.sessionId))
}

async function stopTerminal(termId: string): Promise<void> {
  forgetOutput(termId)
  await api.kill(termId)
  disposeTerminal(termId)
}

function keepClosedTabs(pane: PaneState, tabs: TermState[]): KeptSession[] {
  if (pane.relay) return []
  const state = store.state
  const view = derivePanes(state).find((item) => item.pane.id === pane.id)
  const matches = matchAll(state)
  const additions: KeptSession[] = tabs.flatMap((tab) => {
    if (tab.agent === 'shell' || !state.settings.projects.some((project) => project.id === pane.projectId)) return []
    const sessionId = tab.sessionId || (tab.agent === 'claude' ? matches.claude.get(tab.id)?.sessionId
      : tab.agent === 'codex' ? matches.codex.get(tab.id)?.sessionId
      : matches.agy.get(tab.id)?.sessionId)
    if (!sessionId) return []
    const observed = tab.agent === 'claude' ? sessionDisplayName(matches.claude.get(tab.id))
      : tab.agent === 'codex' ? matches.codex.get(tab.id)?.name
      : matches.agy.get(tab.id)?.name
    const kind = tab.agent
    const earlier = state.settings.keptSessions.find((item) => sameKept(item, { agent: kind, sessionId }))
    const own = tab.name ?? (earlier?.renamed ? earlier.title : undefined)
    const tag = tab.tag ?? earlier?.tag
    const branch = view?.branch ?? earlier?.branch
    const title = own || observed?.trim() || tab.titleHint || (tab.label !== tab.agent ? tab.label : null) || (tab.id === pane.activeTabId && view?.named ? view.title : null) || tab.label
    return [{ projectId: pane.projectId, agent: tab.agent, sessionId, title, closedAt: Date.now(), ...(own ? { renamed: true as const } : {}), ...(tag ? { tag } : {}), ...(branch ? { branch } : {}) }]
  })
  if (additions.length === 0) return []
  const keys = new Set(additions.map((item) => `${item.agent}:${item.sessionId}`))
  const keptSessions = [...state.settings.keptSessions.filter((item) => !keys.has(`${item.agent}:${item.sessionId}`)), ...additions]
  store.set((current) => ({ ...current, settings: { ...current.settings, keptSessions } }))
  void saveSettings({ keptSessions })
  return additions
}

// Closing is quick and easy to do by mistake, so an agent session offers a way back for a few seconds. Shell tabs have nothing to resume.
function offerReopen(name: string, kept: KeptSession[], reopen: () => Promise<void>): void {
  if (kept.length === 0) return
  toast(`Closed ${name}`, 'info', { label: 'Reopen', run: () => void reopen() })
}

async function reopenTab(paneId: string, session: KeptSession): Promise<void> {
  const open = findOpenSession(store.state, session.agent, session.sessionId)
  if (open) return focusOpenSession(open)
  const pane = paneById(store.state, paneId)
  if (!pane) {
    await startSession(session.projectId, session.agent, session.sessionId, true, session.title, session)
    return
  }
  const tab: TermState = { ...makeTerm(session.agent, pane.tabs, session.sessionId), titleHint: session.title, name: session.renamed ? session.title : undefined, tag: session.tag, resumeChipAt: Date.now() }
  store.set((s) => mapPane(s, paneId, (p) => ({ ...p, tabs: [...p.tabs, tab], activeTabId: tab.id })))
  persistWorkspace()
  await launch(paneId, tab.id, true)
}

// The pane comes back at the end of the grid; move it to the slot it left when that slot is still there.
async function reopenPane(kept: KeptSession[], index: number): Promise<void> {
  const [first, ...rest] = kept
  const open = findOpenSession(store.state, first.agent, first.sessionId)
  if (open) return focusOpenSession(open)
  const number = await startSession(first.projectId, first.agent, first.sessionId, true, first.title, first)
  const pane = store.state.panes[number - 1]
  if (!pane) return
  for (const extra of rest) await reopenTab(pane.id, extra)
  movePane(pane.id, index)
}

export function removeKeptSession(agent: AgentKind, sessionId: string): void {
  const current = store.state.settings.keptSessions
  const index = current.findIndex((item) => sameKept(item, { agent, sessionId }))
  if (index < 0) return
  const removed = current[index]
  const keptSessions = current.filter((_, i) => i !== index)
  store.set((state) => ({ ...state, settings: { ...state.settings, keptSessions } }))
  void saveSettings({ keptSessions })
  toast(`Removed ${removed.title}`, 'info', { label: 'Undo', run: () => restoreKeptSession(removed, index) })
}

function saveKept(keptSessions: KeptSession[]): void {
  store.set((state) => ({ ...state, settings: { ...state.settings, keptSessions } }))
  void saveSettings({ keptSessions })
}

export function renameKeptSession(agent: AgentKind, sessionId: string, name: string): void {
  saveKept(renameKept(store.state.settings.keptSessions, { agent, sessionId }, name))
}

export function tagKeptSession(agent: AgentKind, sessionId: string, tag: SessionTag | null): void {
  saveKept(tagKept(store.state.settings.keptSessions, { agent, sessionId }, tag))
}

function primaryAgentTab(paneId: string): TermState | undefined {
  const pane = paneById(store.state, paneId)
  return pane ? primaryTab(pane) : undefined
}

/** Names the pane's session for the user; the agent's own name stays underneath and comes back if this is never set. */
export function renameSession(paneId: string, raw: string): void {
  const name = cleanSessionName(raw)
  const tab = primaryAgentTab(paneId)
  if (!name || !tab || tab.agent === 'shell') return
  const relay = paneById(store.state, paneId)?.relay
  // A relay's tabs share one name, and its saved record carries it for the Resume list.
  if (relay) {
    store.set((s) => mapPane(s, paneId, (p) => ({ ...p, tabs: p.tabs.map((t) => (t.agent === 'shell' ? t : { ...t, name })) })))
    const relays = store.state.settings.relays.map((item) => (item.id === relay.id ? { ...item, title: name } : item))
    store.set((s) => ({ ...s, settings: { ...s.settings, relays } }))
    void saveSettings({ relays })
    persistWorkspace()
    return
  }
  store.set((s) => mapTerm(s, tab.id, (t) => ({ ...t, name })))
  persistWorkspace()
}

export function tagSession(paneId: string, tag: SessionTag | null): void {
  const tab = primaryAgentTab(paneId)
  if (!tab || tab.agent === 'shell') return
  store.set((s) => mapTerm(s, tab.id, (t) => ({ ...t, tag: tag ?? undefined })))
  persistWorkspace()
  // A stale closed entry would bring a removed tag back when this session is closed again.
  const sessionId = sessionIdOf(tab, matchAll(store.state))
  if (sessionId) tagKeptSession(tab.agent, sessionId, tag)
}

/** Reopens closed sessions one after another, oldest first so the newest ends up focused. Over a few, it asks first. */
export async function reopenKeptSessions(project: Project, sessions: KeptSession[], dayLabel: string): Promise<void> {
  const open = openSessionKeys(store.state)
  const todo = sessions.filter((session) => !open.has(keptSessionKey(session))).reverse()
  if (todo.length === 0) return
  if (todo.length > REOPEN_CONFIRM_OVER) {
    const confirmed = await confirmDialog({
      title: `Reopen ${todo.length} sessions in ${project.name}?`,
      body: `This starts ${todo.length} closed sessions from ${dayLabel} in ${project.name}, one after another.`,
      confirmLabel: `Reopen ${todo.length} sessions`,
      danger: false
    })
    if (!confirmed) return
  }
  for (const session of todo) await startSession(project.id, session.agent, session.sessionId, true, session.title, session)
}

function restoreKeptSession(session: KeptSession, index: number): void {
  if (!projectById(store.state, session.projectId)) return
  const keptSessions = insertKept(store.state.settings.keptSessions, session, index)
  store.set((state) => ({ ...state, settings: { ...state.settings, keptSessions } }))
  void saveSettings({ keptSessions })
}

function removeTab(state: AppState, paneId: string, termId: string): AppState {
  const pane = paneById(state, paneId)
  if (!pane) return state
  const tabs = pane.tabs.filter((t) => t.id !== termId)
  if (tabs.length === 0) return removePane(state, paneId)
  const index = pane.tabs.findIndex((t) => t.id === termId)
  const activeTabId = pane.activeTabId === termId ? tabs[Math.min(index, tabs.length - 1)].id : pane.activeTabId
  return mapPane(state, paneId, (p) => ({ ...p, tabs, activeTabId }))
}

function removePane(state: AppState, paneId: string): AppState {
  const large = largeOf(state)
  const index = state.panes.findIndex((p) => p.id === paneId)
  const panes = state.panes.filter((p) => p.id !== paneId)
  const neighbour = panes[Math.min(index, panes.length - 1)]
  const closing = state.panes[index]?.compare?.id
  const focusedId = state.focusedId === paneId ? (neighbour?.id ?? null) : state.focusedId
  return {
    ...state,
    panes: closing ? panes.map((p) => (p.compare?.id === closing ? { ...p, compare: undefined } : p)) : panes,
    focusedId,
    // The large pane closing hands the spot to whatever is focused next, or the first pane.
    largePaneId: large === paneId ? resolveLargePane(panes.map((p) => p.id), focusedId, null, false) : large,
    // Closing the shown session in the focus view moves to its neighbour instead of leaving the view.
    maximizedId: state.maximizedId === paneId ? (neighbour?.id ?? null) : state.maximizedId
  }
}

export async function closeTerminal(paneId: string, termId: string): Promise<void> {
  const pane = paneById(store.state, paneId)
  const tab = pane?.tabs.find((t) => t.id === termId)
  if (!pane || !tab) return
  if (pane.tabs.length === 1) return closePane(paneId)
  const view = derivePanes(store.state).find((v) => v.pane.id === paneId)
  if (tab.agent !== 'shell' && view?.primaryTabId === tab.id && confirmsClose(view.status)) {
    const project = view.project?.name ?? 'this project'
    const confirmed = await confirmDialog({
      ...closeCopy(tab.label),
      body: `${AGENT_NAMES[tab.agent]} is still working in this terminal in ${project}. Closing stops it. Its files stay on disk.`
    })
    if (!confirmed) return
  }
  const kept = keepClosedTabs(pane, [tab])
  await stopTerminal(termId)
  store.set((s) => removeTab(s, paneId, termId))
  persistWorkspace()
  offerReopen(kept[0]?.title ?? tab.label, kept, () => reopenTab(paneId, kept[0]))
}

export async function closePane(paneId: string): Promise<void> {
  const view = derivePanes(store.state).find((v) => v.pane.id === paneId)
  if (!view) return
  if (!confirmsClose(view.status)) {
    await closeAndOffer(paneId, view.title)
    return
  }
  const project = view.project?.name ?? 'this project'
  const hasAgent = view.pane.tabs.some((t) => t.agent !== 'shell')
  const agentName = AGENT_NAMES[view.agent === 'shell' ? 'claude' : view.agent]
  const others = view.pane.tabs.length - 1
  const extra = others === 0 ? '' : others === 1 ? ' Its 1 other terminal stops too.' : ` Its ${others} other terminals stop too.`
  const body = hasAgent
    ? `${agentName} is still working on it in ${project}. Closing stops it. Its files stay on disk.${extra}`
    : `A command is still running in ${project}. Closing stops the terminal${view.pane.tabs.length === 1 ? '' : 's'}.`
  const confirmed = await confirmDialog({ ...closeCopy(view.title), body })
  if (!confirmed) return
  await closeAndOffer(paneId, view.title)
}

export async function closeAndOffer(paneId: string, name: string): Promise<void> {
  const index = store.state.panes.findIndex((p) => p.id === paneId)
  const relayId = store.state.panes[index]?.relay?.id
  const kept = await discardPane(paneId)
  if (relayId) toast(`Closed ${name}`, 'info', { label: 'Reopen', run: () => void import('./relayActions').then((module) => module.reopenRelay(relayId)) })
  else offerReopen(name, kept, () => reopenPane(kept, index))
}

export async function discardPane(paneId: string): Promise<KeptSession[]> {
  const pane = paneById(store.state, paneId)
  if (!pane) return []
  const kept = keepClosedTabs(pane, pane.tabs)
  await Promise.all(pane.tabs.map((t) => stopTerminal(t.id)))
  store.set((s) => removePane(s, paneId))
  persistWorkspace()
  return kept
}

export function focusPane(paneId: string, keepMaximized = false): void {
  leaveBoard()
  const state = store.state
  const stays = keepMaximized && state.maximizedId !== null
  if (state.view === 'grid' && state.focusedId === paneId && (stays || state.maximizedId === null || state.maximizedId === paneId)) return
  store.set((s) => ({
    ...s,
    focusedId: paneId,
    view: 'grid',
    maximizedId: stays ? s.maximizedId : s.maximizedId ? paneId : null,
    detailsPaneId: s.detailsPaneId === paneId ? paneId : null,
    timelinePaneId: s.timelinePaneId === paneId ? paneId : null
  }))
  persistWorkspace()
}

export function focusPaneFromNotification(paneId: string): void {
  if (!store.state.panes.some((pane) => pane.id === paneId)) return
  leaveBoard()
  store.set((s) => ({
    ...s,
    focusedId: paneId,
    view: 'grid',
    maximizedId: s.maximizedId ? paneId : null,
    detailsPaneId: null,
    sidebarOverride: null,
    onboardingOpen: false,
    quickPickOpen: false,
    paletteOpen: false,
    layoutsOpen: false,
    themePickerOpen: false,
    updatePopoverOpen: false,
    whatsNew: null
  }))
  persistWorkspace()
}

export function focusRelative(delta: number): void {
  const { panes, focusedId } = store.state
  if (panes.length === 0) return
  const current = Math.max(0, panes.findIndex((p) => p.id === focusedId))
  focusPane(panes[(current + delta + panes.length) % panes.length].id)
}

export function focusNextAttention(): boolean {
  const { panes, focusedId, attention } = store.state
  const target = nextAttentionPane(panes.map((p) => p.id), focusedId, attention)
  if (target) focusPane(target)
  return target !== null
}

/**
 * Answers a permission prompt in the pane's primary agent tab after checking its current screen.
 * This works independently of attention state; checking the screen prevents a stray reply from
 * submitting the prompt box. `true` accepts the highlighted choice, `false` denies, and a number
 * selects that numbered option (for example, Allow always).
 */
export function answerPermission(paneId: string, choice: boolean | number): boolean {
  const view = derivePanes(store.state).find((v) => v.pane.id === paneId)
  const tabId = view?.primaryTabId
  const tail = tabId ? (getTerminal(tabId)?.tailText(PERMISSION_TAIL_ROWS) ?? '') : ''
  if (!tabId || !detectPermissionPrompt(tail, view?.agent)) return false
  getTerminal(tabId)?.invalidatePermission()
  const allow = choice !== false
  recordApproval(paneId, allow, tail, Date.now())
  void api.remoteAccess?.recordApproval(tabId, allow, tail).catch(() => undefined)
  api.write(tabId, choice === true ? '\r' : choice === false ? '\x1b' : String(choice))
  return true
}

/** The agent tab's screen tail, used to show what a permission prompt asks. */
export function permissionTail(paneId: string): string {
  const tabId = derivePanes(store.state).find((v) => v.pane.id === paneId)?.primaryTabId
  return tabId ? (getTerminal(tabId)?.tailText(PERMISSION_TAIL_ROWS) ?? '') : ''
}

export function findInPane(paneId: string): void {
  const pane = paneById(store.state, paneId)
  if (pane) getTerminal(pane.activeTabId)?.openSearch()
}

export function focusPaneAt(index: number): void {
  const pane = store.state.panes[index]
  if (pane) focusPane(pane.id)
}

export function movePane(paneId: string, toIndex: number, focus = true): void {
  const panes = store.state.panes
  const from = panes.findIndex((p) => p.id === paneId)
  const to = from < 0 ? from : clampMoveIndex(panes, from, Math.max(0, Math.min(panes.length - 1, toIndex)))
  if (from < 0 || from === to) return
  store.patch(focus ? { panes: moveItem(panes, from, to), focusedId: paneId } : { panes: moveItem(panes, from, to) })
  persistWorkspace()
}

export function moveTab(paneId: string, termId: string, toIndex: number): void {
  const pane = paneById(store.state, paneId)
  if (!pane) return
  const tabs = moveById(pane.tabs, termId, toIndex)
  if (tabs === pane.tabs) return
  store.set((s) => mapPane(s, paneId, (p) => ({ ...p, tabs })))
  persistWorkspace()
}

export function setPinned(paneId: string, pinned: boolean): void {
  if (!paneById(store.state, paneId)) return
  store.set((s) => ({
    ...s,
    panes: s.panes.map((p) => {
      if (p.id === paneId) return { ...p, pinned: pinned ? true : undefined }
      return pinned && p.pinned ? { ...p, pinned: undefined } : p
    })
  }))
  persistWorkspace()
}

export function setStarred(paneId: string, starred: boolean): void {
  if (!paneById(store.state, paneId)) return
  store.set((s) => ({ ...s, panes: setStarredPanes(s.panes, paneId, starred) }))
  persistWorkspace()
}

export function toggleStarred(paneId: string): void {
  const target = paneById(store.state, paneId)
  if (target) setStarred(paneId, target.starred !== true)
}

export function togglePinned(paneId?: string): void {
  const target = paneById(store.state, paneId ?? store.state.focusedId)
  if (target) setPinned(target.id, target.pinned !== true)
}

export function setSplits(splits: GridSplits): void {
  store.patch({ splits })
  persistWorkspace()
}

export function movePaneBy(paneId: string, delta: number): void {
  const index = store.state.panes.findIndex((p) => p.id === paneId)
  if (index >= 0) movePane(paneId, index + delta)
}

export function toggleMaximize(paneId?: string): void {
  if (store.state.settings.sessionsLayout === 'panel') return setSessionsLayout('grid')
  queueMicrotask(() => void refreshGitChanges())
  const target = paneId ?? store.state.focusedId
  if (!target || !paneById(store.state, target)) return
  leaveBoard()
  const leaving = store.state.maximizedId === target
  store.set((s) => ({
    ...s,
    focusedId: target,
    view: 'grid',
    maximizedId: s.maximizedId === target ? null : target,
    detailsPaneId: null,
    timelinePaneId: null,
    sidebarOverride: null
  }))
  persistWorkspace()
  if (leaving) focusPaneInput(target)
}

/** After leaving full screen the keyboard goes back into the session you were in: its terminal, or its chat box in Chat view. */
export function focusPaneInput(paneId: string): void {
  requestAnimationFrame(() => {
    const pane = paneById(store.state, paneId)
    if (!pane || store.state.focusedId !== paneId) return
    const chat = document.querySelector<HTMLElement>(`.pane[data-pane-id="${CSS.escape(paneId)}"] .chat-input`)
    if (chat && chat.offsetParent !== null) return chat.focus()
    getTerminal(pane.activeTabId)?.focus()
  })
}

export function restoreGrid(): void {
  if (store.state.settings.sessionsLayout === 'panel') return setSessionsLayout('grid')
  const was = store.state.maximizedId
  if (was) {
    store.set((s) => ({ ...s, focusedId: was, maximizedId: null, detailsPaneId: null, timelinePaneId: null, sidebarOverride: null }))
    persistWorkspace()
    focusPaneInput(was)
  }
}

export function openDetails(paneId: string): void {
  if (!paneById(store.state, paneId)) return
  leaveBoard()
  queueMicrotask(() => void refreshGitChanges())
  store.set((s) => ({ ...s, focusedId: paneId, view: 'grid', maximizedId: paneId, detailsPaneId: paneId, timelinePaneId: null, sidebarOverride: null }))
  persistWorkspace()
}

export function closeDetails(): void {
  if (store.state.detailsPaneId) store.set((s) => ({ ...s, detailsPaneId: null }))
}

export function toggleDetails(paneId: string): void {
  if (store.state.detailsPaneId === paneId) closeDetails()
  else openDetails(paneId)
}

function updateProjectFont(state: AppState, projectId: string, fontSize: number): AppState {
  const projects = state.settings.projects.map((p) => (p.id === projectId ? { ...p, fontSize } : p))
  return { ...state, settings: { ...state.settings, projects } }
}

function saveProjects(): void {
  void saveSettings({ projects: store.state.settings.projects })
}

export function setPaneFont(paneId: string, size: number): void {
  const pane = paneById(store.state, paneId)
  if (!pane) return
  const fontSize = clampFontSize(size)
  store.set((s) => updateProjectFont(mapPane(s, paneId, (p) => ({ ...p, fontSize })), pane.projectId, fontSize))
  saveProjects()
  persistWorkspace()
}

export function zoomPane(paneId: string, delta: number): void {
  const pane = paneById(store.state, paneId)
  if (pane) setPaneFont(paneId, pane.fontSize + delta)
}

export function zoomAll(delta: number): void {
  store.set((s) => sharedZoomState(s, delta))
  saveProjects()
  persistWorkspace()
}

export function toggleSidebar(): void {
  const state = store.state
  const maximized = state.view === 'grid' && state.maximizedId !== null
  const collapsed = state.sidebarOverride ?? (maximized || state.settings.sidebarCollapsed)
  if (maximized) {
    store.patch({ sidebarOverride: !collapsed })
    return
  }
  store.set((s) => ({
    ...s,
    sidebarOverride: null,
    settings: { ...s.settings, sidebarCollapsed: !collapsed }
  }))
  void saveSettings({ sidebarCollapsed: !collapsed })
}

const toggled = (ids: readonly string[], id: string): string[] => (ids.includes(id) ? ids.filter((item) => item !== id) : [...ids, id])

export function toggleProjectExpanded(projectId: string): void {
  const foldedProjects = toggled(store.state.settings.foldedProjects, projectId)
  store.set((s) => ({ ...s, settings: { ...s.settings, foldedProjects } }))
  void saveSettings({ foldedProjects })
}

export function toggleClosedSessions(projectId: string): void {
  const foldedClosedSessions = toggled(store.state.settings.foldedClosedSessions, projectId)
  store.set((s) => ({ ...s, settings: { ...s.settings, foldedClosedSessions } }))
  void saveSettings({ foldedClosedSessions })
}

export function toggleClosedShowAll(projectId: string): void {
  store.set((s) => ({ ...s, closedShowAll: { ...s.closedShowAll, [projectId]: !s.closedShowAll[projectId] } }))
}

export async function clearClosedSessions(projectId: string): Promise<void> {
  const project = projectById(store.state, projectId)
  if (!project) return
  const openKeys = openSessionKeys(store.state)
  const closed = closedSessionsFor(store.state.settings.keptSessions, projectId, openKeys)
  if (closed.length === 0) return
  const count = `${closed.length} closed session${closed.length === 1 ? '' : 's'}`
  const confirmed = await confirmDialog({
    title: `Clear closed sessions in ${project.name}?`,
    body: `This removes ${count} from the ${project.name} list in the sidebar. The sessions stay on disk and can still be found with Resume.`,
    confirmLabel: `Clear ${count} in ${project.name}`
  })
  if (!confirmed) return
  const cleared = new Set(closed.map(keptSessionKey))
  const keptSessions = store.state.settings.keptSessions.filter((item) => !cleared.has(keptSessionKey(item)))
  store.set((s) => ({ ...s, settings: { ...s.settings, keptSessions } }))
  void saveSettings({ keptSessions })
}

export function openSessionKeys(state: AppState): Set<string> {
  return new Set(state.panes.flatMap((pane) => pane.tabs.flatMap((tab) => tab.sessionId ? [`${tab.agent}:${tab.sessionId}`] : [])))
}

export function showView(view: AppState['view']): void {
  store.patch({ view })
}

let settingsReturnView: AppState['view'] = 'grid'

/** Leaves Settings for the view it was opened from (Sessions when that is unknown). */
export function leaveSettings(toSessions = false): void {
  showView(toSessions ? 'grid' : settingsReturnView)
}

export function openSettings(section?: AppState['settingsSection']): void {
  if (store.state.view !== 'settings') settingsReturnView = store.state.view
  store.set((s) => ({
    ...s,
    view: 'settings',
    settingsSection: section ?? s.settingsSection,
    themePickerOpen: false,
    updatePopoverOpen: false,
    layoutsOpen: false
  }))
}

export function showSettingsSection(settingsSection: AppState['settingsSection']): void {
  store.patch({ settingsSection })
}

export function setHighlights(highlights: HighlightSettings): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, highlights } }))
  void saveSettings({ highlights })
}

export async function resetHighlightRules(): Promise<void> {
  const current = store.state.settings.highlights
  const defaults = defaultHighlightRules()
  if (sameRules(current.rules, defaults)) return
  const count = current.rules.length
  const names = count === 0 ? 'your empty rule list' : `your ${count} rule${count === 1 ? '' : 's'} (${describeRules(current.rules, 12)})`
  const confirmed = await confirmDialog({
    title: 'Reset highlight rules?',
    body: `This replaces ${names} with the ${defaults.length} default rules.`,
    confirmLabel: `Replace ${count} rule${count === 1 ? '' : 's'}`
  })
  if (confirmed) setHighlights({ ...current, rules: defaults })
}

export function setPaletteShortcut(paletteShortcut: string): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, paletteShortcut } }))
  void saveSettings({ paletteShortcut })
}

/** Makes a pane the large one in Calm focus and focuses it. */
export function makeLarge(paneId: string | null = store.state.focusedId): void {
  const state = store.state
  if (!paneId || !canMakeLargePane(state, paneId)) return
  leaveBoard()
  store.set((s) => ({ ...s, largePaneId: paneId, focusedId: paneId, view: 'grid' }))
  persistWorkspace()
}

/** Whether the Make large command applies to this pane right now. */
export function canMakeLargePane(state: AppState, paneId: string): boolean {
  if (state.maximizedId !== null || !state.panes.some((pane) => pane.id === paneId)) return false
  return canMakeLarge(state.settings.gridStyle, paneUnitIds(state.panes), largeOf(state), paneId)
}

/** Turning the switch on makes the focused session large; turning it off keeps today's large one. */
export function setFocusMovesSelected(focusMovesSelected: boolean): void {
  if (store.state.settings.focusMovesSelected === focusMovesSelected) return
  store.set((s) => {
    const next = { ...s, settings: { ...s.settings, focusMovesSelected } }
    return { ...next, largePaneId: largeOf(focusMovesSelected ? next : s) }
  })
  void saveSettings({ focusMovesSelected })
  persistWorkspace()
}

export function toggleOthersPanel(): void {
  const othersCollapsed = !store.state.settings.othersCollapsed
  store.set((s) => ({ ...s, settings: { ...s.settings, othersCollapsed } }))
  void saveSettings({ othersCollapsed })
}

export function setRelayInMenu(relayInMenu: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, relayInMenu } }))
  void saveSettings({ relayInMenu })
}

export function setShowRecap(showRecap: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, showRecap } }))
  void saveSettings({ showRecap })
}

export function setSleepHiddenTerminals(sleepHiddenTerminals: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, sleepHiddenTerminals } }))
  void saveSettings({ sleepHiddenTerminals })
}

export function setShowTerminalImages(showTerminalImages: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, showTerminalImages } }))
  void saveSettings({ showTerminalImages })
}

export function setLimitLineLength(limitLineLength: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, limitLineLength } }))
  void saveSettings({ limitLineLength })
}

export function setReadingOnScroll(readingOnScroll: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, readingOnScroll } }))
  void saveSettings({ readingOnScroll })
}

export function setFontLigatures(fontLigatures: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, fontLigatures } }))
  void saveSettings({ fontLigatures })
}

export function setDimOtherPanes(dimOtherPanes: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, dimOtherPanes } }))
  void saveSettings({ dimOtherPanes })
}

export function setLiveActivityMotion(liveActivityMotion: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, liveActivityMotion } }))
  void saveSettings({ liveActivityMotion })
}

/** The In this chat row height: comfortable, or compact for small windows. Saved with the Side panel settings. */
export function setInventoryDensity(inventoryDensity: InventoryDensity): void {
  const sidePanel = { ...store.state.settings.sidePanel, inventoryDensity }
  store.set((s) => ({ ...s, settings: { ...s.settings, sidePanel } }))
  void saveSettings({ sidePanel })
}

export function setColorSessionsByTag(colorSessionsByTag: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, colorSessionsByTag } }))
  void saveSettings({ colorSessionsByTag })
}

export function setSidebarCollapsed(sidebarCollapsed: boolean): void {
  store.set((s) => ({ ...s, sidebarOverride: null, settings: { ...s.settings, sidebarCollapsed } }))
  void saveSettings({ sidebarCollapsed })
}

export function setSidebarSort(sidebarSort: SidebarSort): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, sidebarSort } }))
  void saveSettings({ sidebarSort })
}

export function setRailShowEmpty(railShowEmpty: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, railShowEmpty } }))
  void saveSettings({ railShowEmpty })
}

export function setSidebarHideEmpty(sidebarHideEmpty: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, sidebarHideEmpty } }))
  void saveSettings({ sidebarHideEmpty })
}

export function openDataFolder(): void {
  const folder = store.state.info.userData
  if (folder) void api.quickOpen('explorer', folder)
}

export function showFullChangelog(): void {
  closeWhatsNew()
  openSettings('changelog')
}

export function showProjectsTab(projectsTab: AppState['projectsTab']): void {
  store.patch({ projectsTab })
}

export function openQuickPick(preset: AgentPreset = 'default'): void {
  store.patch({
    quickPickOpen: true,
    quickPickPreset: preset,
    quickPickMode: 'new',
    themePickerOpen: false,
    layoutsOpen: false
  })
}

export function openResumePicker(projectId?: string): void {
  store.patch({
    quickPickOpen: true,
    quickPickMode: 'resume',
    resumeProjectId: projectId ?? null,
    themePickerOpen: false,
    layoutsOpen: false
  })
}

export function setQuickPickMode(mode: AppState['quickPickMode']): void {
  store.patch({ quickPickMode: mode })
}

export function toggleLayouts(open?: boolean): void {
  store.set((s) => ({
    ...s,
    layoutsOpen: open ?? !s.layoutsOpen,
    quickPickOpen: false,
    themePickerOpen: false,
    updatePopoverOpen: false
  }))
}

export function openPalette(): void {
  store.patch({
    paletteOpen: true,
    quickPickOpen: false,
    themePickerOpen: false,
    updatePopoverOpen: false,
    layoutsOpen: false
  })
}

export function closePalette(): void {
  if (store.state.paletteOpen) store.patch({ paletteOpen: false })
}

export function openOnboarding(): void {
  store.patch({ onboardingOpen: true, themePickerOpen: false, quickPickOpen: false })
}

export function dismissOnboarding(): void {
  store.set((s) => ({ ...s, onboardingOpen: false, settings: { ...s.settings, onboardingDismissed: true } }))
  void saveSettings({ onboardingDismissed: true })
}

export function closeQuickPick(): void {
  store.patch({ quickPickOpen: false })
}

export function toggleThemePicker(open?: boolean): void {
  store.set((s) => ({
    ...s,
    themePickerOpen: open ?? !s.themePickerOpen,
    quickPickOpen: false,
    updatePopoverOpen: false,
    layoutsOpen: false
  }))
}

export function toggleUpdatePopover(open?: boolean): void {
  store.set((s) => ({
    ...s,
    updatePopoverOpen: open ?? !s.updatePopoverOpen,
    themePickerOpen: false,
    quickPickOpen: false,
    layoutsOpen: false
  }))
}

export function setUpdateState(update: UpdateState): void {
  store.set((s) => ({ ...s, update, updatePopoverOpen: s.updatePopoverOpen && update.mode !== 'dev' && showUpdatePill(update) }))
}

export async function runUpdateAction(action: 'check' | 'download' | 'retry' | 'dismiss' | 'restart'): Promise<void> {
  if (action === 'dismiss') toggleUpdatePopover(false)
  if (action === 'download' || action === 'retry') store.patch({ updatePopoverOpen: true })
  const call = {
    check: api.checkForUpdate,
    download: api.downloadUpdate,
    retry: api.retryUpdate,
    dismiss: api.dismissUpdate,
    restart: api.restartToUpdate
  }[action]
  await call()
}

export function openUpdateLink(url: string): void {
  void api.openUpdateLink(url)
}

export function setFullAccess(agent: AgentKind, value: boolean): void {
  const fullAccess = { ...store.state.settings.fullAccess, [agent]: value }
  store.set((s) => ({ ...s, settings: { ...s.settings, fullAccess } }))
  void saveSettings({ fullAccess })
}

export async function setAgyPath(path: string): Promise<void> {
  const agyPath = path.trim()
  store.set((s) => ({ ...s, settings: { ...s.settings, agyPath } }))
  await saveSettings({ agyPath })
  await refreshAgentTools(true)
}

export function setAutoUpdateCheck(value: boolean): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, autoUpdateCheck: value } }))
  void saveSettings({ autoUpdateCheck: value })
}

export function openWhatsNew(): void {
  const version = store.state.info.version
  store.set((s) => ({
    ...s,
    themePickerOpen: false,
    updatePopoverOpen: false,
    whatsNew: { version, from: null, entries: entriesUpTo(CHANGELOG_ENTRIES, version) }
  }))
}

export function closeWhatsNew(): void {
  const { whatsNew } = store.state
  if (!whatsNew) return
  store.patch({ whatsNew: null })
  if (store.state.settings.lastSeenVersion !== whatsNew.version) {
    store.set((s) => ({ ...s, settings: { ...s.settings, lastSeenVersion: whatsNew.version } }))
    void saveSettings({ lastSeenVersion: whatsNew.version })
  }
}

export function initWhatsNew(): void {
  const { info, settings } = store.state
  const hasExistingData = settings.projects.length > 0
  const lastSeen = effectiveLastSeen(settings.lastSeenVersion, hasExistingData)
  const decision = decideWhatsNew(info.version, lastSeen, CHANGELOG_ENTRIES)
  if (decision.show) {
    store.patch({ whatsNew: { version: info.version, from: decision.from, entries: decision.entries } })
  } else if (decision.record || (settings.lastSeenVersion === null && hasExistingData)) {
    const record = decision.record ?? info.version
    store.set((s) => ({ ...s, settings: { ...s.settings, lastSeenVersion: record } }))
    void saveSettings({ lastSeenVersion: record })
  }
}

async function findMissingProjects(projects: Project[]): Promise<string[]> {
  const checks = await Promise.all(projects.map(async (project) => ((await api.checkFolder(project.folder)).ok ? null : project.id)))
  return checks.filter((id): id is string => id !== null)
}

/** The 5 second branch poll: skipped while the window is hidden, and run once when it comes back. */
export function pollBranches(): void {
  if (!document.hidden) void refreshBranches()
}

export async function refreshBranches(): Promise<void> {
  const state = store.state
  const folders = new Set<string>()
  const matches = matchAll(state)
  for (const pane of state.panes) {
    const folder = workFolderOfPane(state, pane, matches)
    if (folder) folders.add(folder)
  }
  const branchFolders = new Set([...folders, ...state.settings.projects.map((project) => project.folder)])
  const entries = await Promise.all([...branchFolders].map(async (f) => [f, await api.gitBranch(f)] as const))
  const changed = entries.some(([folder, branch]) => store.state.branches[folder] !== branch)
  if (changed) store.set((s) => ({ ...s, branches: { ...s.branches, ...Object.fromEntries(entries) } }))
  const missing = await findMissingProjects(store.state.settings.projects)
  if (missing.join('\n') !== store.state.missingProjects.join('\n')) store.set((s) => ({ ...s, missingProjects: missing }))
  const syncs = await Promise.all([...folders].map(async (f) => [f, await api.gitSync(f)] as const))
  const known = store.state.gitSync
  if (syncs.some(([folder, value]) => JSON.stringify(known[folder] ?? null) !== JSON.stringify(value))) {
    store.set((s) => ({ ...s, gitSync: { ...s.gitSync, ...Object.fromEntries(syncs) } }))
  }
}

export function setTheme(id: string): void {
  store.set((s) => ({ ...s, settings: { ...s.settings, theme: { ...s.settings.theme, id } } }))
  applyTheme(store.state.settings.theme)
  void saveSettings({ theme: store.state.settings.theme })
}

export function setImage(patch: Partial<BackgroundImage>): void {
  const image = { ...store.state.settings.theme.image, ...patch }
  const enabled = image.enabled && image.path !== null
  const theme = { ...store.state.settings.theme, image: { ...image, enabled } }
  store.set((s) => ({ ...s, settings: { ...s.settings, theme } }))
  applyTheme(theme, 'path' in patch)
  void saveSettings({ theme })
}

export function createProject(folder: string, name?: string): Project {
  const project: Project = { id: newId(), name: name || folderName(folder), folder, defaultAgent: 'claude' }
  store.set((s) => ({ ...s, settings: { ...s.settings, projects: [...s.settings.projects, project] } }))
  saveProjects()
  return project
}

export async function addProject(): Promise<Project | null> {
  const folder = await api.pickFolder()
  return folder ? createProject(folder) : null
}

export function updateProject(
  projectId: string,
  change: Partial<Pick<Project, 'name' | 'folder' | 'defaultAgent' | 'iconPath' | 'noIcon' | 'color'>>
): void {
  const projects = store.state.settings.projects.map((p) => (p.id === projectId ? { ...p, ...change } : p))
  store.set((s) => ({ ...s, settings: { ...s.settings, projects } }))
  saveProjects()
}

export async function locateProject(projectId: string): Promise<void> {
  const folder = await api.pickFolder()
  if (!folder) return
  updateProject(projectId, { folder })
  await refreshBranches()
}

/** Asks for an image and shows it on the project's rail tile instead of the folder's own icon or the initials. Says why when the file is not usable. */
export async function changeProjectIcon(projectId: string): Promise<void> {
  const picked = await api.pickProjectIcon()
  if (!picked) return
  if (!picked.ok) return toast(picked.error)
  updateProject(projectId, { iconPath: picked.path, noIcon: undefined })
}

/** Goes back to the icon the folder ships, if any. */
export function useDetectedIcon(projectId: string): void {
  updateProject(projectId, { iconPath: undefined, noIcon: undefined })
}

export function setProjectColor(projectId: string, color: string | undefined): void {
  updateProject(projectId, { color })
}

/** Shows the project's initials even when its folder ships an icon. */
export function useInitials(projectId: string): void {
  updateProject(projectId, { iconPath: undefined, noIcon: true })
}

export function pinProject(projectId: string, pinned: boolean): void {
  const projects = setProjectPinned(store.state.settings.projects, projectId, pinned)
  store.set((s) => ({ ...s, settings: { ...s.settings, projects } }))
  saveProjects()
}

export function moveProjectInList(projectId: string, direction: MoveDirection): void {
  if (!canMoveProject(store.state.settings.projects, projectId, direction)) return
  const projects = moveProject(store.state.settings.projects, projectId, direction)
  store.set((s) => ({ ...s, settings: { ...s.settings, projects } }))
  saveProjects()
}

export function reorderProject(projectId: string, targetId: string): void {
  if (!canDropProject(store.state.settings.projects, projectId, targetId)) return
  const projects = moveProjectTo(store.state.settings.projects, projectId, targetId)
  store.set((s) => ({ ...s, settings: { ...s.settings, projects } }))
  saveProjects()
}

/** Saves an order made from the displayed list and, outside Manual sort, switches to Manual so the order sticks. */
function keepDisplayedOrder(projects: Project[], displayed: Project[]): void {
  if (projects.every((project, index) => project.id === displayed[index]?.id)) return
  const before = store.state.settings
  const switched = before.sidebarSort !== 'manual'
  store.set((s) => ({ ...s, settings: { ...s.settings, projects, sidebarSort: 'manual' } }))
  void saveSettings({ projects, ...(switched ? { sidebarSort: 'manual' as const } : {}) })
  if (switched) toast('Switched to your own order, starting from this list. Your earlier order was replaced.', 'info', {
    label: 'Undo',
    run: () => {
      const current = new Map(store.state.settings.projects.map((project) => [project.id, project]))
      const restored = before.projects.flatMap((project) => {
        const found = current.get(project.id)
        current.delete(project.id)
        return found ? [found] : []
      }).concat([...current.values()])
      store.set((s) => ({ ...s, settings: { ...s.settings, projects: restored, sidebarSort: before.sidebarSort } }))
      void saveSettings({ projects: restored, sidebarSort: before.sidebarSort })
    }
  })
}

export function reorderProjectFromDisplay(displayedIds: readonly string[], projectId: string, targetId: string): void {
  const before = store.state.settings.projects
  if (!canDropProject(before, projectId, targetId)) return
  keepDisplayedOrder(reorderFromDisplay(before, displayedIds, projectId, targetId), seedOrder(before, displayedIds))
}

export function moveProjectFromDisplay(displayedIds: readonly string[], projectId: string, direction: MoveDirection): void {
  const before = store.state.settings.projects
  keepDisplayedOrder(moveFromDisplay(before, displayedIds, projectId, direction), seedOrder(before, displayedIds))
}

export async function removeProject(projectId: string): Promise<void> {
  const project = projectById(store.state, projectId)
  if (!project) return
  const open = store.state.panes.filter((p) => p.projectId === projectId)
  const body =
    open.length > 0
      ? `This removes ${project.name} from Dawsha and stops its ${open.length} open session${open.length === 1 ? '' : 's'}. The folder stays on disk.`
      : `This removes ${project.name} from Dawsha. The folder stays on disk.`
  const confirmed = await confirmDialog({
    title: `Remove ${project.name}?`,
    body,
    confirmLabel: `Remove ${project.name}`
  })
  if (!confirmed) return
  for (const pane of open) await discardPane(pane.id)
  const projects = store.state.settings.projects.filter((p) => p.id !== projectId)
  const keptSessions = store.state.settings.keptSessions.filter((s) => s.projectId !== projectId)
  const tasks = store.state.settings.tasks.filter((task) => task.projectId !== projectId)
  const foldedProjects = store.state.settings.foldedProjects.filter((id) => id !== projectId)
  const foldedClosedSessions = store.state.settings.foldedClosedSessions.filter((id) => id !== projectId)
  store.set((s) => ({ ...s, settings: { ...s.settings, projects, keptSessions, tasks, foldedProjects, foldedClosedSessions } }))
  void saveSettings({ projects, keptSessions, tasks, foldedProjects, foldedClosedSessions })
}

export function buildPane(saved: SavedPane, project: Project, paneId = newId()): PaneState {
  const tabs: TermState[] = []
  const record = saved.relayId ? store.state.settings.relays.find((item) => item.id === saved.relayId) : undefined
  for (const tab of saved.tabs) {
    tabs.push({ ...makeTerm(tab.agent, tabs, tab.sessionId), label: tab.label, titleHint: tab.titleHint, from: tab.from, baseline: tab.baseline, name: tab.name, tag: tab.tag, view: tab.view, ...(record && tab.agent !== 'shell' ? { fullAccess: record.fullAccess } : {}) })
  }
  return {
    id: paneId,
    projectId: project.id,
    tabs,
    activeTabId: tabs[Math.min(saved.activeIndex, tabs.length - 1)].id,
    fontSize: clampFontSize(saved.fontSize),
    folder: saved.folder,
    compare: saved.compare,
    worktree: saved.worktree,
    pinned: saved.pinned === true ? true : undefined,
    starred: saved.starred === true ? true : undefined,
    care: saved.care,
    ...(record ? { relay: { id: record.id, active: record.activeAgent } } : {})
  }
}

export async function restoreWorkspace(): Promise<void> {
  const { settings } = store.state
  const restored: PaneState[] = []
  for (const saved of settings.workspace.panes) {
    const project = projectById(store.state, saved.projectId)
    if (project) restored.push(buildPane(saved, project, saved.paneId))
  }
  if (restored.length === 0) return
  const focused = restored[Math.min(settings.workspace.focusedIndex, restored.length - 1)]
  const pinned = restored.findIndex((pane) => pane.pinned === true)
  store.patch({
    panes: starredFirst(restored.map((pane, index) => (pane.pinned && index !== pinned ? { ...pane, pinned: undefined } : pane))),
    focusedId: focused.id,
    largePaneId: restored[settings.workspace.largeIndex ?? -1]?.id ?? focused.id,
    maximizedId: settings.sessionsLayout === 'panel' ? focused.id : (restored[settings.workspace.maximizedIndex ?? -1]?.id ?? null),
    splits: settings.workspace.splits ?? {}
  })
  if (settings.workspace.panes.some((pane) => !pane.paneId)) persistWorkspace()
  void refreshBranches()
  void refreshGitChanges()
  const launches = restored.flatMap((pane) => pane.tabs.map((tab) => ({ pane, tab })))
  const resume = restoreResumeFlags(
    launches.map(({ pane, tab }) => ({ agent: tab.agent, sessionId: tab.sessionId, folder: pane.folder ?? projectById(store.state, pane.projectId)?.folder ?? '' }))
  )
  await Promise.all(launches.map(({ pane, tab }, index) => launch(pane.id, tab.id, resume[index])))
}

/** Live Claude sessions changed: save the workspace when a tab now shows a different conversation. */
export function setClaudeSessions(sessions: AppState['sessions']): void {
  const before = matchSignature(matchAll(store.state).claude)
  store.patch({ sessions })
  const matched = matchAll(store.state).claude
  if (matchSignature(matched) === before) return
  // Keep each tab's own id in step with its live conversation (it follows /clear), so a match that later
  // disappears never makes the save fall back to the conversation the tab was first resumed from.
  store.set((state) => ({
    ...state,
    panes: state.panes.map((pane) => ({
      ...pane,
      tabs: pane.tabs.map((tab) => {
        const live = tab.agent === 'claude' ? matched.get(tab.id)?.sessionId : undefined
        return live && live !== tab.sessionId ? { ...tab, sessionId: live } : tab
      })
    }))
  }))
  persistWorkspace()
}

export function setCodexSessions(codexSessions: CodexSession[]): void {
  store.set((state) => adoptCodexIds({ ...state, codexSessions }))
}

export function setAgySessions(agySessions: CodexSession[]): void {
  store.set((state) => adoptAgyIds({ ...state, agySessions }))
}

/** A new agy pane learns its conversation id once its first message creates the conversation, so Restore and Resume can find it. */
function adoptAgyIds(state: AppState): AppState {
  const matched = matchAll(state).agy
  const adopted = new Map<string, string>()
  for (const pane of state.panes) {
    for (const tab of pane.tabs) {
      const hit = tab.agent === 'agy' && !tab.sessionId ? matched.get(tab.id) : undefined
      if (hit) adopted.set(tab.id, hit.sessionId)
    }
  }
  if (adopted.size === 0) return state
  queueMicrotask(persistWorkspace)
  return { ...state, panes: state.panes.map((pane) => ({ ...pane, tabs: pane.tabs.map((tab) => (adopted.has(tab.id) ? { ...tab, sessionId: adopted.get(tab.id) } : tab)) })) }
}

function adoptCodexIds(state: AppState): AppState {
  const matched = matchAll(state).codex
  const headless = new Set(state.codexSessions.filter((s) => s.headless).map((s) => s.sessionId))
  const adopted = new Map<string, string | undefined>()
  for (const pane of state.panes) {
    for (const tab of pane.tabs) {
      if (tab.agent !== 'codex') continue
      const hit = matched.get(tab.id)
      // An earlier version could bind a pane to a background `codex exec` run in the same folder: let go of it.
      if (tab.sessionId && headless.has(tab.sessionId)) adopted.set(tab.id, undefined)
      else if (!tab.sessionId && hit) adopted.set(tab.id, hit.sessionId)
    }
  }
  if (adopted.size === 0) return state
  queueMicrotask(persistWorkspace)
  return {
    ...state,
    panes: state.panes.map((pane) => ({
      ...pane,
      tabs: pane.tabs.map((tab) => (adopted.has(tab.id) ? { ...tab, sessionId: adopted.get(tab.id), resumed: adopted.get(tab.id) ? tab.resumed : false } : tab))
    }))
  }
}

export function setOpsSnapshots(snapshots: OpsSnapshot[]): void {
  store.patch({ opsInfo: Object.fromEntries(snapshots.map((snapshot) => [snapshot.sessionId, snapshot])) })
}

export function setStatusInfos(infos: StatusInfo[]): void {
  store.patch({ statusInfo: Object.fromEntries(infos.map((info) => [info.sessionId, info])) })
}

function visibleFolders(state: AppState): string[] {
  if (state.view !== 'grid' || document.visibilityState !== 'visible') return []
  const folders = new Set<string>()
  const matches = matchAll(state)
  for (const pane of state.panes) {
    if (state.maximizedId && state.maximizedId !== pane.id) continue
    const folder = workFolderOfPane(state, pane, matches)
    if (folder) folders.add(folder)
  }
  return [...folders]
}

export async function refreshGitChanges(): Promise<void> {
  const folders = visibleFolders(store.state)
  const entries = await Promise.all(folders.map(async (f) => [f, await api.gitChanges(f)] as const))
  const known = store.state.gitChanges
  const changed = entries.some(([folder, value]) => JSON.stringify(known[folder]) !== JSON.stringify(value))
  if (changed) store.set((s) => ({ ...s, gitChanges: { ...s.gitChanges, ...Object.fromEntries(entries) } }))
}

export function setSessionInfo(change: Partial<SessionInfoSettings>): void {
  const sessionInfo = { ...store.state.settings.sessionInfo, ...change }
  store.set((s) => ({ ...s, settings: { ...s.settings, sessionInfo } }))
  void saveSettings({ sessionInfo })
}

export function setRecordings(change: Partial<RecordingSettings>): void {
  const recordings = sanitizeRecordings({ ...store.state.settings.recordings, ...change })
  store.set((s) => ({ ...s, settings: { ...s.settings, recordings } }))
  void saveSettings({ recordings })
}

export async function refreshBridge(): Promise<void> {
  const status = await api.bridgeStatus()
  store.set((s) => ({ ...s, bridge: { ...s.bridge, installed: status.installed, error: status.error } }))
}

const BRIDGE_COMMAND_NOTE = 'It then runs your previous status line, if any, and prints its output unchanged.'

export async function enableBridge(): Promise<void> {
  if (store.state.bridge.busy) return
  const preview = await api.bridgePreview()
  if (preview.error) {
    store.set((s) => ({ ...s, bridge: { ...s.bridge, error: preview.error, note: null } }))
    return
  }
  const previous = preview.previousCommand
    ? `Your current status line (${preview.previousCommand}) is backed up and keeps running.`
    : 'You have no status line set today.'
  const confirmed = await confirmDialog({
    title: 'Show live session info?',
    body:
      `This edits ~/.claude/settings.json (${preview.settingsPath}): its statusLine is set to a small script that ` +
      `saves each session's status for Dawsha. ${BRIDGE_COMMAND_NOTE} ${previous} ` +
      'Turning this off puts the previous value back.',
    confirmLabel: 'Edit ~/.claude/settings.json',
    danger: false
  })
  if (!confirmed) return
  await runBridge(() => api.bridgeInstall())
}

export async function disableBridge(): Promise<void> {
  if (store.state.bridge.busy) return
  await runBridge(() => api.bridgeUninstall())
}

async function runBridge(action: () => Promise<{ ok: boolean; error?: string; note?: string }>): Promise<void> {
  store.set((s) => ({ ...s, bridge: { ...s.bridge, busy: true, error: null, note: null } }))
  const result = await action()
  const status = await api.bridgeStatus()
  store.set((s) => ({
    ...s,
    bridge: {
      installed: status.installed,
      busy: false,
      error: result.ok ? status.error : (result.error ?? 'Could not change the status line.'),
      note: result.ok ? (result.note ?? null) : null
    }
  }))
}

export async function refreshAgentTools(force = false): Promise<void> {
  store.set((s) => ({ ...s, agents: { ...s.agents, checking: true } }))
  try {
    const report = await api.checkAgents(force)
    store.set((s) => ({ ...s, agents: { report, checking: false } }))
  } catch {
    store.set((s) => ({ ...s, agents: { ...s.agents, checking: false } }))
  }
}

async function openTaskTab(plan: TaskPlan, command: string, before: TermState['task']): Promise<void> {
  const state = store.state
  const target = paneById(state, state.focusedId)
  const base = { agent: 'shell' as const, command, task: before }
  if (target) {
    const tab: TermState = { ...makeTerm('shell', target.tabs, undefined, plan.label), ...base }
    store.set((s) => ({
      ...mapPane({ ...s, focusedId: target.id, view: 'grid' }, target.id, (p) => ({
        ...p,
        tabs: [...p.tabs, tab],
        activeTabId: tab.id
      }))
    }))
    await launch(target.id, tab.id, false)
    return
  }
  const tab: TermState = { ...makeTerm('shell', [], undefined, plan.label), ...base }
  const pane: PaneState = {
    id: newId(),
    projectId: AGENTS_PROJECT_ID,
    tabs: [tab],
    activeTabId: tab.id,
    fontSize: DEFAULT_FONT_SIZE
  }
  store.set((s) => ({ ...s, largePaneId: largeOf(s), panes: [...s.panes, pane], focusedId: pane.id, view: 'grid', sidebarOverride: null }))
  await launch(pane.id, tab.id, false)
}

/** The native installer is the one command that adds a Claude Code, so say exactly what it runs and where it puts it. */
function confirmClaudeInstall(tool: ToolReport): Promise<boolean> {
  return confirmDialog({
    title: 'Install Claude Code?',
    body: `No Claude Code was found on this computer. Dawsha will run "${toolCommand(tool).text}" in a terminal tab, which installs it to ${claudeNativeLocation(tool.platform)}.`,
    confirmLabel: 'Run installer',
    danger: false
  })
}

export async function runAgentTask(selection: AgentKind[] | 'updates'): Promise<void> {
  const { report } = store.state.agents
  if (!report) return
  const plan = planFor(report.tools, selection)
  if (!plan) return
  const needsNode = report.tools.some((tool) => plan.agents.includes(tool.agent) && toolCommand(tool).needsNode)
  if (needsNode && nodeProblem(report.node)) {
    toast(NODE_NOTE, 'info')
    return
  }
  const fresh = report.tools.find((tool) => tool.agent === 'claude' && !tool.present && plan.agents.includes('claude'))
  if (fresh && !(await confirmClaudeInstall(fresh))) return
  const command = joinCommands(plan.commands, store.state.info.shellCommand)
  await openTaskTab(plan, command, { agents: plan.agents, before: report.tools })
}

async function finishAgentTask(tab: TermState, exitCode: number): Promise<void> {
  const task = tab.task
  if (!task) return
  await refreshAgentTools(false)
  const after = store.state.agents.report?.tools ?? []
  const outcomes = task.agents.flatMap((agent) => {
    const before = task.before.find((t) => t.agent === agent)
    return before ? [taskOutcome(before, after.find((t) => t.agent === agent), exitCode)] : []
  })
  if (outcomes.length === 0) return
  toast(outcomes.map((o) => o.text).join(' '), outcomes.every((o) => o.ok) ? 'info' : 'error')
}

export interface OpenSession {
  paneId: string
  termId: string
  number: number
}

export function findOpenSession(state: AppState, agent: AgentKind, sessionId: string): OpenSession | null {
  const matched = (agent === 'claude' ? matchAll(state).claude : agent === 'codex' ? matchAll(state).codex : matchAll(state).agy) as Map<string, { sessionId: string }>
  for (const [index, pane] of state.panes.entries()) {
    for (const tab of pane.tabs) {
      if (tab.agent !== agent || tab.status === 'exited') continue
      if ((tab.sessionId ?? matched.get(tab.id)?.sessionId) === sessionId) {
        return { paneId: pane.id, termId: tab.id, number: index + 1 }
      }
    }
  }
  return null
}

export function focusOpenSession(open: OpenSession): void {
  store.set((s) =>
    mapPane({ ...s, focusedId: open.paneId, view: 'grid', quickPickOpen: false }, open.paneId, (p) => ({
      ...p,
      activeTabId: open.termId
    }))
  )
  persistWorkspace()
}

export interface ResumeOutcome {
  pane: number
  alreadyOpen: boolean
}

export async function resumeInNewPane(session: ResumeSession): Promise<ResumeOutcome> {
  const open = findOpenSession(store.state, session.agent, session.id)
  if (open) {
    focusOpenSession(open)
    return { pane: open.number, alreadyOpen: true }
  }
  const pane = await startSession(session.projectId, session.agent, session.id, true, session.title)
  return { pane, alreadyOpen: false }
}

export async function resumeInFocusedPane(session: ResumeSession): Promise<ResumeOutcome> {
  const state = store.state
  const open = findOpenSession(state, session.agent, session.id)
  if (open) {
    focusOpenSession(open)
    return { pane: open.number, alreadyOpen: true }
  }
  const pane = paneById(state, state.focusedId)
  if (!pane || pane.projectId !== session.projectId) {
    if (pane) toast('The focused pane belongs to another project, so the session opened in a new pane.', 'info')
    return resumeInNewPane(session)
  }
  const active = pane.tabs.find((t) => t.id === pane.activeTabId)
  if (!active) return resumeInNewPane(session)
  if (active.agent !== 'shell' && active.status !== 'exited') {
    const project = projectById(state, pane.projectId)?.name ?? 'this project'
    const confirmed = await confirmDialog({
      title: `Replace ${active.label}?`,
      body: `This stops the ${AGENT_NAMES[active.agent]} terminal ${active.label} in ${project} and resumes '${session.title}' in its place. Its files stay on disk.`,
      confirmLabel: `Replace ${active.label}`
    })
    if (!confirmed) return { pane: 0, alreadyOpen: false }
  }
  await stopTerminal(active.id)
  const others = pane.tabs.filter((t) => t.id !== active.id)
  const tab: TermState = { ...makeTerm(session.agent, others, session.id), titleHint: session.title, resumeChipAt: Date.now() }
  store.set((s) =>
    mapPane({ ...s, focusedId: pane.id, view: 'grid', quickPickOpen: false }, pane.id, (p) => ({
      ...p,
      tabs: p.tabs.map((t) => (t.id === active.id ? tab : t)),
      activeTabId: tab.id
    }))
  )
  persistWorkspace()
  await launch(pane.id, tab.id, true)
  return { pane: store.state.panes.findIndex((p) => p.id === pane.id) + 1, alreadyOpen: false }
}

export async function startInFocusedPane(projectId: string, agent: AgentKind | undefined): Promise<number> {
  const state = store.state
  const pane = paneById(state, state.focusedId)
  const project = projectById(state, projectId)
  if (!pane || !project || pane.projectId !== projectId) return startSession(projectId, agent)
  await addTab(pane.id, agent ?? agentOf(project))
  return state.panes.findIndex((p) => p.id === pane.id) + 1
}
