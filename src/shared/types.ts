import type { SessionBaseline } from './gitStatus'
import type { SessionsLayout } from './board'
import type { GridStyle } from './gridStyle'
import type { HighlightSettings } from './highlights'
import type { RecordingSettings } from './recordings'
import type { RemoteActivityEntry } from './remoteActivity'
import type { RemoteCapabilities } from './remoteCapabilities'
import type { SessionTag } from './sessionTags'
import type { ChatView, SessionViews } from './chatLog'
import type { SessionCare } from './sessionCare'
export type AgentKind = 'claude' | 'codex' | 'agy'
export type TabAgent = AgentKind | 'shell'
export type SessionStatus = 'busy' | 'idle'

export interface Project {
  id: string
  name: string
  folder: string
  defaultAgent: AgentKind
  fontSize?: number
  pinned?: boolean
  /** An image the user picked for the project's rail tile. */
  iconPath?: string
  /** Show initials even when the folder ships an icon. */
  noIcon?: boolean
  /** The accent colour the owner picked from the project palette; unset means the one its name gives. */
  color?: string
  /** Reviewed setup command for new worktrees, plus the one-time local-file suggestion choice. */
  worktreeSetup?: { command: string; prompted: boolean }
}

export interface BackgroundImage {
  enabled: boolean
  path: string | null
  dim: number
  blur: number
}

export interface ThemeSettings {
  id: string
  /** An accent swatch id from accents.ts; empty keeps the theme's own accent. */
  accent?: string
  image: BackgroundImage
}

export interface CompareSide {
  path: string
  branch: string
}

export interface CompareNames {
  a: CompareSide
  b: CompareSide
}

export interface CompareLink {
  id: string
  slot: 'a' | 'b'
  prompt: string
  repo: string
  sides: CompareNames | null
}

/** A git worktree Dawsha made for one pane, so the pane can merge back into the checkout it came from. */
export interface PaneWorktree {
  repo: string
  path: string
  branch: string
  pullRequestId?: number
}

/** A saved way to start a session: agent, project, an optional own worktree and an optional first prompt. */
export interface SessionPreset {
  id: string
  name: string
  agent: TabAgent
  projectId: string
  worktree: boolean
  prompt: string
}

export interface SavedTab {
  agent: TabAgent
  label: string
  titleHint?: string
  sessionId?: string
  from?: AgentKind
  baseline?: SessionBaseline
  /** The user's own name for this session, shown instead of the one the agent reports. */
  name?: string
  tag?: SessionTag
  /** Terminal or Chat, once the user picked one for this session. */
  view?: ChatView
}

export interface SavedPane {
  /** The live pane ID, kept in the startup workspace for pane-scoped history. */
  paneId?: string
  projectId: string
  folder?: string
  compare?: CompareLink
  worktree?: PaneWorktree
  tabs: SavedTab[]
  activeIndex: number
  fontSize: number
  pinned?: boolean
  /** Pinned to the top of the sidebar and the session tabs; not the same as `pinned`, the pane beside a large one. */
  starred?: boolean
  /** Unread, a note, a snooze and a when-done rule; kept across restarts. */
  care?: SessionCare
  /** The relay chat this pane is, by its id in Settings. */
  relayId?: string
}

export interface GridSplit {
  cols: number[]
  rows: number[]
}

export type GridSplits = Record<string, GridSplit>

export interface Workspace {
  panes: SavedPane[]
  focusedIndex: number
  /** Index of the large pane in Calm focus; absent in older saves. */
  largeIndex?: number
  /** Index of the pane shown on its own (the focus view or the Side panel), so a restart opens it again; absent in older saves. */
  maximizedIndex?: number
  splits?: GridSplits
}

export interface SavedLayout {
  id: string
  name: string
  createdAt: number
  focusedIndex: number
  panes: SavedPane[]
  splits?: GridSplits
}

export interface KeptSession {
  projectId: string
  agent: AgentKind
  sessionId: string
  title: string
  closedAt: number
  /** The title was typed by the user, so it stays the session's name when reopened. */
  renamed?: true
  tag?: SessionTag
  /** The git branch the session was on when it closed, to guess a tag for the closed row. */
  branch?: string
  /** Why it closed on its own, for example "Merged as PR #34". */
  note?: string
}

export interface ProjectTask {
  id: string
  projectId: string
  title: string
  note: string
  createdAt: number
  sessionKeys: string[]
  events: { id: string; kind: 'note' | 'commit'; text: string; at: number }[]
}

export interface ScheduleRunRecord {
  at: number
  status: 'started' | 'failed'
  paneId?: string
  error?: string
}

export interface ScheduledRun {
  id: string
  name: string
  projectId: string
  agent: 'claude' | 'codex'
  prompt: string
  days: number[]
  hour: number
  minute: number
  onceAt?: number
  worktree: boolean
  lastRunAt?: number
  lastCheckedAt?: number
  /** Newest first, at most 20. */
  runs: ScheduleRunRecord[]
}

export interface QueuedPrompt {
  id: string
  projectId: string
  name: string
  prompt: string
  agent?: 'claude' | 'codex'
  state: 'queued' | 'running' | 'done' | 'failed'
  paneId?: string
  error?: string
  createdAt: number
}

export interface SessionInfoSettings {
  notifications: boolean
  sound: boolean
}

export interface Settings {
  version: 2
  companion: import('./companion').CompanionSettings
  agentStatus: import('./settingsSchema').AgentStatusSettings
  http: import('./http/types').HttpSettings
  /** Opt-in: regular Claude and Codex panes get the dawsha-missions MCP (read status, create unapproved drafts). Local to this PC. */
  missionAgentAccess?: boolean
  devops: import('./devops').DevopsSettings
  projects: Project[]
  /** Most recently used projects for desktop launch actions, local to this PC. */
  recentProjectIds: string[]
  spendLimits: Record<string, { amountUsd: number; period: 'day' | 'week' }>
  /** Per project: the run commands to run after each reply that changed files. */
  turnChecks: import('./turnChecks').TurnChecksSettings
  theme: ThemeSettings
  sidebarCollapsed: boolean
  /** How the sidebar orders projects: by recent activity, by name, or the stored (manual) order. */
  sidebarSort: import('./sidebarModel').SidebarSort
  /** Hides projects that have no sessions from the sidebar. */
  sidebarHideEmpty: boolean
  /** The collapsed rail shows projects without open sessions inline instead of behind the dots tile. */
  railShowEmpty: boolean
  dimOtherPanes: boolean
  /** The In this chat tab animates what the agent touches as it works: new rows, repeat reads and edits, counts. */
  liveActivityMotion: boolean
  showRecap: boolean
  sleepHiddenTerminals: boolean
  shellDrawerHeight: number
  notifyLongCommands: boolean
  /** Notify when every step of a session's to-do list is done. */
  notifyTodoDone: boolean
  /** Notify when a to-do step has run a long time with no log activity. */
  notifyTodoStuck: boolean
  showTerminalImages: boolean
  /** Ask before a terminal program sets the clipboard (OSC 52). Off by default; writes only, never reads. */
  fontLigatures: boolean
  /** Opens the reading view when you scroll far back in a terminal. Ctrl+Alt+R opens it any time. */
  readingOnScroll: boolean
  limitLineLength: boolean
  /** How a new session of each agent opens: as its terminal or as a chat drawn from its log. */
  sessionViews: SessionViews
  /** The view each session was last left in, by agent and session id, so a resume opens the same way. */
  chatViews: Record<string, ChatView>
  /** Prompts the person named and kept, offered first in the chat's / list. */
  savedPrompts: import('./savedPrompts').SavedPrompt[]
  // Relay chat: the saved relays, and whether New session offers one.
  relays: import('./relay').RelayRecord[]
  relayInMenu: boolean
  colorSessionsByTag: boolean
  sidebarWidth: number
  othersCollapsed: boolean
  sessionsLayout: SessionsLayout
  /** Pane, frame and tone styles (Settings > Appearance). */
  appearance: import('./appearance').AppearanceSettings
  /** The always-on-top Mini window. */
  miniWindow: import('./appearance').MiniWindowSettings
  /** Pull request watching options per project: merge command and tidy-up after a merge. */
  pullRequests: import('./prSettings').PrSettings
  /** This PC's close and sign-in preferences. Sign-in enablement is read from the OS. */
  desktop: import('./desktopSettings').DesktopSettings
  trayNoticeShown: boolean
  warnUsageLimits: boolean
  /** Dev ports lists system, Dawsha's own and non-local listeners too. */
  showAllPorts: boolean
  /** Settings > Accounts: how Dawsha switches between saved Claude logins. */
  accounts: import('./accounts').AccountSettings
  /** Show a short card about what happened when the owner comes back after 20 minutes or more. */
  catchUp: boolean
  /** Whether Dawsha polls GitHub for each session's pull request. */
  watchPullRequests: boolean
  warnedUsageWindows: import('./limitWarnings').WarnedWindows
  /** The Side panel layout: whether the panel is open, how wide, and its tab. */
  sidePanel: import('./sidePanel').SidePanelSettings
  /** How the sessions grid arranges panes: calm focus (one large pane) or mission control (equal tiles). */
  gridStyle: GridStyle
  /** Calm focus: the session you select takes the large spot. Off, the large session stays put. */
  focusMovesSelected: boolean
  sessionInfo: SessionInfoSettings
  onboardingDismissed: boolean
  tourSeen: boolean
  workspace: Workspace
  /** Trusted new worktrees whose setup has not succeeded or been bypassed. */
  pendingWorktreeSetups?: import('./terminalSetup').PendingWorktreeSetup[]
  layouts: SavedLayout[]
  keptSessions: KeptSession[]
  /** Ids of projects whose session list is folded in the sidebar. */
  foldedProjects: string[]
  /** Ids of projects whose "Closed sessions" group is folded in the sidebar. */
  foldedClosedSessions: string[]
  /** Folded Files sections, the inspector and the bottom panel. */
  /** The code editor of the Files view. */
  filesEditor: 'monaco' | 'codemirror'
  filesLayout: import('./filesLayout').FilesLayout
  /** Open files of the Files view, by project id (at most FILES_TABS_MAX each). */
  filesTabs: Record<string, string[]>
  /** The Tests view: rerun the affected tests on save, and show coverage. */
  filesTesting: { rerunOnSave: boolean; coverage: boolean }
  /** Optional PlantUML jar on this computer. Empty uses the consented, verified download. */
  plantumlJarPath: string
  /** Locally saved run commands, kept separate from portable preferences. */
  runCommands: import('./runCommands').RunOverrides
  /** The user's own names and links for tickets on the Work dashboard, by ticket key. */
  ticketNotes: import('./ticketNotes').TicketNotes
  /** Home dashboard widgets, order and sizes. */
  homeLayout: import('./homeLayout').HomeLayout
  /** The owner's own to-dos on Home, keyed to this PC's projects. */
  homeTodos: import('./homeTodos').HomeTodo[]
  /** The owner's notes for each day on Home, by local day key (YYYY-MM-DD). */
  homeNotes: Record<string, string>
  tasks: ProjectTask[]
  scheduledRuns: ScheduledRun[]
  queuedPrompts: QueuedPrompt[]
  queueConcurrency: number
  queueAgent: 'claude' | 'codex'
  lastSeenVersion: string | null
  autoUpdateCheck: boolean
  paletteShortcut: string
  fullAccess: FullAccess
  /** Where the owner says agy lives; empty means look on PATH and in its install folder. */
  agyPath: string
  remoteAccess: RemoteAccessSettings
  highlights: HighlightSettings
  recordings: RecordingSettings
  /** Review comments on diffs, open and sent, newest last. */
  reviewDrafts: import('./reviewDrafts').ReviewDraft[]
  /** Saved ways to start a session; they name this PC's projects, so they are not exported. */
  presets: SessionPreset[]
  legacyModelCacheCleared: boolean
  /** Your own keys for commands, by command id. A command without an entry keeps its default. */
  keybindings: import('./keybindings').KeybindingOverrides
  /** Whether Dawsha keeps the text you copy inside it. The history itself is encrypted in user data. */
  clipboardHistory: boolean
}

export type FullAccess = Record<AgentKind, boolean>

export interface RemoteAccessSettings {
  allowedEmail: string
  capabilities: RemoteCapabilities
  autoReconnect: boolean
  notifyLinkChange: boolean
  approvalsNotify: boolean
  approvalsOnlyWhenAway: boolean
  approvalsAwayMinutes: number
  approvalsAllowConfigEdits: boolean
}

export type RemoteAccessPatch = Omit<Partial<RemoteAccessSettings>, 'capabilities'> & { capabilities?: Partial<RemoteCapabilities> }

export interface RemoteAccessDevice {
  id: string
  name: string
  pairedAt: number
  lastSeenAt: number
}

export interface RemoteAccessState {
  status: 'off' | 'setup-required' | 'connecting' | 'reconnecting' | 'available' | 'dropped'
  enabled: boolean
  url: string | null
  message: string
  notice: string | null
  devices: RemoteAccessDevice[]
  pairing: { code: string; expiresAt: number } | null
  permissions: RemoteAccessSettings
  droppedAt: number | null
  linkChangedAt: number | null
  roundTripMs: number | null
  checkedAt: number | null
  activity: RemoteActivityEntry[]
}

export interface SettingsLoadResult {
  settings: Settings
  warning: string | null
  agentRules?: readonly import('./agentRules/types').AgentRule[]
}

export interface SessionFile {
  pid: number
  sessionId: string
  cwd: string
  name?: string
  nameSource?: string
  firstPrompt?: string
  status?: string
  startedAt?: number
  updatedAt?: number
  procStart?: string | number
  permissionDenied?: boolean
  /** Claude Code's own label: `interactive` for a terminal session; print and SDK runs say otherwise. */
  kind?: string
}

export interface CodexSession {
  firstPrompt?: string
  nameSource?: string
  sessionId: string
  cwd: string
  name?: string
  startedAt: number
  updatedAt: number
  status: SessionStatus
  model?: string
  contextPercent?: number
  /** A `codex exec` or sub-agent run, never the conversation in a terminal pane. */
  headless?: boolean
}

export type ModelFamily = 'opus' | 'sonnet' | 'haiku' | 'fable' | 'codex' | 'other'

export interface RateLimitWindow {
  key: string
  label: string
  percent: number
  resetsAt: number | null
  family?: ModelFamily
}

export interface StatusInfo {
  sessionId: string
  modelId: string | null
  modelName: string | null
  family: ModelFamily
  cwd: string | null
  costUsd: number | null
  contextPercent: number | null
  rateLimits: RateLimitWindow[]
  receivedAt: number
}

export interface GitChanges {
  files: number
  added: number
  removed: number
}

export interface ResumeEntry {
  id: string
  title: string
  modifiedAt: number
}

export interface ResumeSession {
  nameSource?: string
  /** Transcript metadata reused by the work dashboard. */
  workBranch?: string | null
  lastActivityAt?: number
  /** When the session was active (from its sampled activity); work time is counted from these. */
  activeSpans?: [number, number][]
  agent: AgentKind
  id: string
  title: string
  projectId: string
  modifiedAt: number
  startedAt: number
  messageCount: number
  model?: string
  firstPrompt?: string
  lastAssistant?: string
  matchExcerpt?: string
  /** Set on the one entry that stands for a whole relay chat. */
  relayId?: string
}

export interface ResumeQuery {
  projectId?: string
  agent?: AgentKind
  query?: string
  searchContent?: boolean
  limit?: number
}

export type QuickOpenKind = 'vscode' | 'explorer' | 'visualstudio'

export interface BridgePreview {
  settingsPath: string
  previousCommand: string | null
  error: string | null
}

export interface BridgeStatus {
  installed: boolean
  settingsPath: string
  error: string | null
}

export type BridgeResult = { ok: true; note?: string } | { ok: false; error: string }

export interface NotifyRequest {
  permission?: import('./notificationAction').NotificationPermission
  /** Waiting sessions flash through the badge transition, independently of notifications. */
  flash?: boolean
  paneId: string
  title: string
  body: string
  /** Project and agent, shown in small type under the body on Windows. */
  attribution?: string
  sound: boolean
}

export interface SpawnRequest {
  id: string
  /** The pane this terminal belongs to; agents see it as DAWSHA_PANE_ID. Defaults to the terminal id. */
  paneId?: string
  projectId?: string
  agent: TabAgent
  cwd: string
  resume: boolean
  sessionId?: string
  cols: number
  rows: number
  command?: string
  prompt?: string
  /** Preset shell input, delivered only after worktree setup has succeeded or been bypassed. */
  initialInput?: string
  title?: string
  fullAccess?: boolean
  desktopVisible?: boolean
  remoteManaged?: boolean
}

export interface RemoteSessionStarted {
  id: string
  projectId: string
  agent: AgentKind
  pid: number
  sessionId?: string
}

export type SpawnResult = { ok: true; pid: number } | { ok: false; error: string }

export interface RepoProbe {
  isRepo: boolean
  hasCommits: boolean
  branch: string | null
}

export type WorktreeResult = { ok: true; side: CompareSide } | { ok: false; error: string }

export type WorktreesResult = { ok: true; sides: CompareNames } | { ok: false; error: string }

export interface WorktreeRemoval {
  repo: string
  path: string
  branch: string
  force: boolean
}

export type GitResult = { ok: true } | { ok: false; error: string }

export interface FolderCheck {
  ok: boolean
  error?: string
}

export interface AppInfo {
  claudeCommand: string
  codexCommand: string
  shellCommand: string
  home: string
  userData: string
  version: string
  /** False when the environment turns off opening Home at start (the e2e runs, which expect Sessions). */
  homeOnStart?: boolean
}

export const DEFAULT_FONT_SIZE = 15
export const MIN_FONT_SIZE = 10
export const MAX_FONT_SIZE = 28

export const clampFontSize = (value: number): number =>
  Math.min(MAX_FONT_SIZE, Math.max(MIN_FONT_SIZE, Math.round(value)))
