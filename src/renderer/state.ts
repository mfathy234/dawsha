import { defaultSettings } from '../shared/settingsSchema'
import type { AgentPreset } from '../shared/quickPick'
import type { SyncCounts } from '../shared/gitBranches'
import type { AgentsReport, ToolReport } from '../shared/agentTools'
import type { Attention } from '../shared/attention'
import { emptySnapshot, type UsageSnapshot } from '../shared/sessionCost'
import type { OpsSnapshot } from '../shared/opsFeed'
import type { ProcessActivity } from '../shared/processActivity'
import type { ChangelogEntry } from '../shared/changelog'
import { initialUpdateState, type UpdateState } from '../shared/updates'
import type {
  AgentKind,
  AppInfo,
  CompareLink,
  PaneWorktree,
  CodexSession,
  GeminiSession,
  GitChanges,
  GridSplits,
  Project,
  SessionFile,
  Settings,
  StatusInfo,
  TabAgent
} from '../shared/types'
import type { SessionBaseline } from '../shared/gitStatus'
import type { SessionTag } from '../shared/sessionTags'
import type { ChatView } from '../shared/chatLog'
import type { CrewIdentity, CrewLaunch } from '../shared/crew'
import type { AvatarState } from '../shared/crewLive'
import type { GoalLive } from '../shared/crewLead'
import type { SessionCare } from '../shared/sessionCare'

export interface TermState {
  id: string
  agent: TabAgent
  label: string
  titleHint?: string
  sessionId?: string
  pid?: number
  startedAt: number
  status: 'starting' | 'running' | 'exited'
  exitCode?: number
  resumed?: boolean
  resumeChipAt?: number
  retried?: boolean
  command?: string
  prompt?: string
  from?: AgentKind
  baseline?: SessionBaseline
  task?: { agents: AgentKind[]; before: ToolReport[] }
  /** The user's own name for the session; it wins over the name the agent reports. */
  name?: string
  tag?: SessionTag
  /** Terminal or Chat, once the user picked one for this session; absent means the remembered view or the default. */
  view?: ChatView
  /** The crew member this session works as, kept so the pane keeps its identity after a restart. */
  crew?: CrewIdentity
  /** What the first start of a crew run needs; spent after the spawn. */
  crewLaunch?: CrewLaunch
  crewFullAccess?: boolean
  /** Set on a session started with Try another way: where it came from, until Dawsha restarts. */
  triedFrom?: { title: string; at?: number; number: number }
}

export interface PaneState {
  id: string
  projectId: string
  tabs: TermState[]
  activeTabId: string
  fontSize: number
  folder?: string
  /** The saved working folder is unavailable; retain the session until it is located or closed. */
  missingFolder?: string
  compare?: CompareLink
  worktree?: PaneWorktree
  pinned?: boolean
  /** Pinned to the top of the sidebar and the session tabs; kept ahead of the other panes. */
  starred?: boolean
  /** Unread, a note, a snooze and a when-done rule. */
  care?: SessionCare
  /** Set when an agent opened this pane with dawsha agent start; kept as history after agent control is turned off. */
  openedBy?: { paneId: string; agent: AgentKind; name: string }
}

export type QuickPickMode = 'new' | 'resume'

export type View = 'grid' | 'projects' | 'agents' | 'skills' | 'usage' | 'work' | 'settings' | 'replay' | 'files' | 'crew' | 'inbox' | 'http' | 'brief' | 'pr-review'

export interface ReplayRef {
  id: string
  returnView: View
}

export type SettingsSection = 'general' | 'appearance' | 'notifications' | 'agents' | 'agent-status' | 'http' | 'accounts' | 'connected-accounts' | 'mcp' | 'features' | 'import' | 'updates' | 'highlights' | 'changelog' | 'about' | 'remote'

export type ProjectsTab = 'projects' | 'tasks' | 'instructions'

export interface AgentsState {
  report: AgentsReport | null
  checking: boolean
}

export const AGENTS_PROJECT_ID = '__agents__'

export interface BridgeState {
  installed: boolean
  busy: boolean
  error: string | null
  note: string | null
}

export interface WhatsNewView {
  version: string
  from: string | null
  entries: ChangelogEntry[]
}

export interface AppState {
  terminalProgress: Record<string, { value: import('../shared/terminalOsc').TerminalProgress; at: number }>
  ready: boolean
  settings: Settings
  panes: PaneState[]
  focusedId: string | null
  /** The large pane in Calm focus when selecting a session does not move it; see resolveLargePane. */
  largePaneId: string | null
  maximizedId: string | null
  splits: GridSplits
  view: View
  pullRequestReview: { ref: import('../shared/devops').PrRef; returnView: View; externalUrl?: string } | null
  replay: ReplayRef | null
  replayPickerOpen: boolean
  settingsSection: SettingsSection
  projectsTab: ProjectsTab
  instructionsProject: string | null
  sessions: SessionFile[]
  codexSessions: CodexSession[]
  geminiSessions: GeminiSession[]
  branches: Record<string, string | null>
  /** Ids of projects whose folder no longer exists on disk. */
  missingProjects: string[]
  gitSync: Record<string, SyncCounts | null>
  statusInfo: Record<string, StatusInfo>
  opsInfo: Record<string, OpsSnapshot>
  processActivity: Record<string, ProcessActivity[]>
  detailsPaneId: string | null
  timelinePaneId: string | null
  boardPeekId: string | null
  /** The agent peek over the layout (drawer or sheet), or null when closed. */
  peek: import('../shared/peek').PeekState | null
  gitChanges: Record<string, GitChanges | null>
  usage: UsageSnapshot
  attention: Record<string, Attention>
  /** The live state of each crew run's avatar, by pane id. */
  crewStates: Record<string, AvatarState>
  /** What each active goal shows right now: the plan, the open question and Maya's notes. */
  goalLive: Record<string, GoalLive>
  waiting: Record<string, boolean>
  /** What agents asked to do through dawsha agent and the person has not answered yet. Not saved. */
  agentRequests: readonly import('../shared/agentApprovals').ApprovalRequest[]
  /** The pull request each session opened, by pane id, as the main process last read it. */
  prWatch: Record<string, import('../shared/prWatch').PrWatchState>
  bridge: BridgeState
  agents: AgentsState
  windowFocused: boolean
  now: number
  sidebarOverride: boolean | null
  closedShowAll: Record<string, boolean>
  quickPickOpen: boolean
  quickPickPreset: AgentPreset
  quickPickMode: QuickPickMode
  resumeProjectId: string | null
  onboardingOpen: boolean
  paletteOpen: boolean
  layoutsOpen: boolean
  themePickerOpen: boolean
  update: UpdateState
  updatePopoverOpen: boolean
  whatsNew: WhatsNewView | null
  info: AppInfo
}

export const initialState = (): AppState => ({
  terminalProgress: {},
  ready: false,
  settings: defaultSettings(),
  panes: [],
  focusedId: null,
  largePaneId: null,
  maximizedId: null,
  splits: {},
  view: 'grid',
  pullRequestReview: null,
  replay: null,
  replayPickerOpen: false,
  settingsSection: 'general',
  projectsTab: 'projects',
  instructionsProject: null,
  sessions: [],
  codexSessions: [],
  geminiSessions: [],
  branches: {},
  missingProjects: [],
  gitSync: {},
  statusInfo: {},
  opsInfo: {},
  processActivity: {},
  detailsPaneId: null,
  timelinePaneId: null,
  boardPeekId: null,
  peek: null,
  gitChanges: {},
  usage: emptySnapshot(),
  attention: {},
  crewStates: {},
  goalLive: {},
  waiting: {},
  agentRequests: [],
  prWatch: {},
  bridge: { installed: false, busy: false, error: null, note: null },
  agents: { report: null, checking: false },
  windowFocused: true,
  now: Date.now(),
  sidebarOverride: null,
  closedShowAll: {},
  quickPickOpen: false,
  quickPickPreset: 'default',
  quickPickMode: 'new',
  resumeProjectId: null,
  onboardingOpen: false,
  paletteOpen: false,
  layoutsOpen: false,
  themePickerOpen: false,
  update: initialUpdateState(),
  updatePopoverOpen: false,
  whatsNew: null,
  info: { claudeCommand: 'claude.exe', codexCommand: 'codex', geminiCommand: 'gemini', shellCommand: 'powershell.exe', home: '', userData: '', version: '' }
})

type Listener = (state: AppState) => void

class Store {
  private current: AppState = initialState()
  private readonly listeners = new Set<Listener>()
  private scheduled = false
  readonly stats = { sets: 0, flushes: 0, listenerMs: 0 }

  get state(): AppState {
    return this.current
  }

  set(update: (state: AppState) => AppState): void {
    this.current = update(this.current)
    this.stats.sets += 1
    if (this.scheduled) return
    this.scheduled = true
    requestAnimationFrame(() => {
      this.scheduled = false
      this.stats.flushes += 1
      const started = performance.now()
      for (const listener of this.listeners) listener(this.current)
      this.stats.listenerMs += performance.now() - started
    })
  }

  patch(partial: Partial<AppState>): void {
    this.set((state) => ({ ...state, ...partial }))
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }
}

export const store = new Store()

export const projectById = (state: AppState, id: string): Project | undefined =>
  state.settings.projects.find((p) => p.id === id) ??
  (id === AGENTS_PROJECT_ID ? { id, name: 'Agent tools', folder: state.info.home, defaultAgent: 'claude' } : undefined)

export const folderOfPane = (state: AppState, pane: PaneState): string | null =>
  pane.folder ?? projectById(state, pane.projectId)?.folder ?? null

export const paneById = (state: AppState, id: string | null): PaneState | undefined =>
  id ? state.panes.find((p) => p.id === id) : undefined

export const mapPane = (state: AppState, id: string, change: (pane: PaneState) => PaneState): AppState => ({
  ...state,
  panes: state.panes.map((pane) => (pane.id === id ? change(pane) : pane))
})

export const mapTerm = (
  state: AppState,
  termId: string,
  change: (term: TermState) => TermState
): AppState => ({
  ...state,
  panes: state.panes.map((pane) =>
    pane.tabs.some((t) => t.id === termId)
      ? { ...pane, tabs: pane.tabs.map((t) => (t.id === termId ? change(t) : t)) }
      : pane
  )
})

export const newId = (): string => crypto.randomUUID()
