import { DEFAULT_COMPANION, sanitizeCompanion } from './companion'
import { isProjectColor } from './projectColor'
import { sanitizePendingWorktrees } from './terminalSetup'
import { sanitizeTicketNotes } from './ticketNotes'
import { defaultHomeLayout, sanitizeHomeLayout } from './homeLayout'
import { sanitizeHomeTodos } from './homeTodos'
import { sanitizeHomeNotes } from './homeStats'
import { checkoutTabsKey } from './filesWorkspace'
import { defaultLayout, parseLayout } from './filesLayout'
import { sanitizeRunOverrides } from './runCommands'
import { sanitizeTurnChecks } from './turnChecks'
import { isAgent } from './agents'
import { DEFAULT_DESKTOP, sanitizeDesktopSettings } from './desktopSettings'
import { sanitizeWarnedWindows } from './limitWarnings'
import { DEFAULT_ACCOUNT_SETTINGS, sanitizeAccountSettings } from './accounts'
import { sanitizePresets } from './sessionPresets'
import { DEFAULT_CHAT_VIEW, isChatView, sanitizeChatViews, sanitizeSessionViews } from './chatLog'
import { isSessionsLayout } from './board'
import { DEFAULT_APPEARANCE, DEFAULT_MINI_WINDOW, sanitizeAppearance, sanitizeMiniWindow } from './appearance'
import { parseMiniHiddenKey } from './miniHidden'
import { sanitizePrSettings } from './prSettings'
import { DEFAULT_GRID_STYLE, isGridStyle } from './gridStyle'
import { sanitizeSavedPrompts } from './savedPrompts'
import { sanitizeRelays } from './relay'
import { isSidebarSort } from './sidebarModel'
import { sanitizeBaseline } from './gitStatus'
import { DEFAULT_THEME_ID, resolveThemeId } from './themes'
import { resolveAccentId } from './accents'
import { sanitizeKeybindings } from './keybindings'
import { formatShortcut, parseShortcut } from './shortcuts'
import { isVersion } from './version'
import { sanitizeSplits } from './splits'
import { clampSidebarWidth, DEFAULT_SIDEBAR_WIDTH } from './sidebarWidth'
import { DEFAULT_SIDE_PANEL, sanitizeSidePanel } from './sidePanel'
import { defaultHighlights, sanitizeHighlights } from './highlights'
import { defaultRecordings, sanitizeRecordings } from './recordings'
import { defaultCapabilities, sanitizeCapabilities } from './remoteCapabilities'
import { sanitizeDrafts } from './reviewDrafts'
import { cleanSessionName, isSessionTag, SESSION_NAME_MAX } from './sessionTags'
import { sanitizeCare } from './sessionCare'
import { DEFAULT_HTTP_SETTINGS, HTTP_BODY_CAP_MAX_BYTES, HTTP_HISTORY_LIMIT_MAX, type HttpSettings } from './http/types'
import { DEVOPS_REFRESH_MINUTES, type DevopsSettings } from './devops'
import {
  DEFAULT_FONT_SIZE,
  clampFontSize,
  type BackgroundImage,
  type CompareLink,
  type CompareNames,
  type FullAccess,
  type KeptSession,
  type PaneWorktree,
  type ProjectTask,
  type ScheduledRun,
  type ScheduleRunRecord,
  type QueuedPrompt,
  type Project,
  type RemoteAccessSettings,
  type SavedLayout,
  type SavedPane,
  type SavedTab,
  type Settings,
  type TabAgent,
  type Workspace
} from './types'

type Raw = Record<string, unknown>

const isRecord = (value: unknown): value is Raw =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

const asString = (value: unknown): string | null =>
  typeof value === 'string' && value.trim() !== '' ? value : null

const clampNumber = (value: unknown, min: number, max: number, fallback: number): number =>
  typeof value === 'number' && Number.isFinite(value) ? Math.min(max, Math.max(min, value)) : fallback

let idCounter = 0
const makeId = (): string => {
  idCounter += 1
  return `p-${Date.now().toString(36)}-${idCounter}`
}

export const DEFAULT_PALETTE_SHORTCUT = 'Ctrl+K'

export const defaultFullAccess = (): FullAccess => ({ claude: true, codex: true, agy: true })
export const defaultRemoteAccess = (): RemoteAccessSettings => ({
  allowedEmail: '',
  capabilities: defaultCapabilities(),
  autoReconnect: true,
  notifyLinkChange: true,
  approvalsNotify: true,
  approvalsOnlyWhenAway: false,
  approvalsAwayMinutes: 3,
  approvalsAllowConfigEdits: false
})

export const defaultImage = (): BackgroundImage => ({ enabled: false, path: null, dim: 60, blur: 0 })

export const AGENT_STATUS_SETTINGS = [
  { key: 'titleSpinner', label: "Use the agent's title spinner to tell when it is working", description: 'Claude, Codex and Antigravity show a spinner in the terminal title while they work. Reading it is faster and more exact than watching the screen.' },
  { key: 'enhancedDetection', label: 'Recognise more approval prompts (MCP, workflows, Codex trust and update)', description: 'MCP servers, workflows, and Codex trust and update prompts show Needs you instead of Working.' },
  { key: 'guardApproval', label: "Don't send text to an agent that is waiting for approval", description: 'Saved prompts, broadcasts and queued tasks wait instead of typing into an approval dialog by mistake.' },
  { key: 'promptStartNotice', label: "Tell me when a sent prompt doesn't start the agent", description: 'If an agent is still idle a few seconds after Dawsha sends it a prompt, you get a quiet notice to check the pane.' },
  { key: 'keepMissingFolders', label: 'Keep panes whose folder is gone, with a warning', description: 'A pane stays in your layout with a warning when its project folder was moved or deleted, instead of disappearing.' },
  { key: 'layoutSnapshots', label: 'Keep layout snapshots', description: 'Dawsha saves your layout as you work, so a crash or a wrong close can be undone. The last 48 are kept, one every 15 minutes at most.' },
  { key: 'peekAgents', label: 'Peek at agents instead of switching layout', description: 'Clicking an agent in the sidebar, the Board or Waiting on you opens a temporary view over your layout. Esc closes it and nothing moves.' },
  { key: 'explainState', label: 'Show why a state was detected', description: 'Hover or click a state badge to see the rule and signal behind it, and report a wrong one.' },
  { key: 'agentControl', label: 'Let agents control Dawsha', description: 'Agents running in Dawsha panes can open panes, send prompts to other agents and wait for them, through the dawsha agent command. Off unless you turn it on.' },
  { key: 'agentControlClaude', label: 'Claude may control Dawsha', description: 'Claude sessions can use the dawsha agent command.' },
  { key: 'agentControlCodex', label: 'Codex may control Dawsha', description: 'Codex sessions can use the dawsha agent command.' },
  { key: 'agentControlAgy', label: 'Antigravity may control Dawsha', description: 'Antigravity sessions can use the dawsha agent command.' },
  { key: 'agentControlAskOpen', label: 'Ask me before an agent opens a pane', description: 'Shows the agent, folder and command first.' },
  { key: 'agentControlAskPrompt', label: 'Ask me before an agent types into another agent', description: 'Shows both sessions and the exact text. Allow once, Always or Deny.' }
] as const

export type AgentStatusKey = typeof AGENT_STATUS_SETTINGS[number]['key']
export type AgentStatusSettings = Record<AgentStatusKey, boolean>
export const AGENT_STATUS_DEFAULT_OFF: readonly AgentStatusKey[] = ['agentControl']
/** The options under the agent control switch; they have their own card, not a goal card. */
export const AGENT_CONTROL_OPTION_KEYS: readonly AgentStatusKey[] = ['agentControlClaude', 'agentControlCodex', 'agentControlAgy', 'agentControlAskOpen', 'agentControlAskPrompt']
export const defaultAgentStatus = (): AgentStatusSettings => ({
  titleSpinner: true, enhancedDetection: true, guardApproval: true,
  promptStartNotice: true, keepMissingFolders: true, layoutSnapshots: true,
  peekAgents: true, explainState: true, agentControl: false,
  agentControlClaude: true, agentControlCodex: true, agentControlAgy: true, agentControlAskOpen: true, agentControlAskPrompt: true
})

function sanitizeAgentStatus(raw: unknown): AgentStatusSettings {
  const value = isRecord(raw) ? raw : {}
  return Object.fromEntries(AGENT_STATUS_SETTINGS.map(({ key }) => [key, AGENT_STATUS_DEFAULT_OFF.includes(key) ? value[key] === true : value[key] !== false])) as AgentStatusSettings
}

export function sanitizeHttpSettings(raw: unknown): HttpSettings {
  const value = isRecord(raw) ? raw : {}
  const agentAccess = ['off', 'ask-writes', 'ask-all', 'never-ask'].includes(String(value.agentAccess))
    ? value.agentAccess as HttpSettings['agentAccess'] : DEFAULT_HTTP_SETTINGS.agentAccess
  return {
    agentAccess,
    trustedWriteEnvironments: Array.isArray(value.trustedWriteEnvironments)
      ? [...new Set(value.trustedWriteEnvironments.filter((id): id is string => typeof id === 'string' && id.length > 0 && id.length <= 200 && !id.includes('\0')))].slice(0, 1000) : [],
    historyLimit: Math.floor(clampNumber(value.historyLimit, 1, HTTP_HISTORY_LIMIT_MAX, DEFAULT_HTTP_SETTINGS.historyLimit)),
    bodyCapBytes: Math.floor(clampNumber(value.bodyCapBytes, 1024, HTTP_BODY_CAP_MAX_BYTES, DEFAULT_HTTP_SETTINGS.bodyCapBytes))
  }
}

function sanitizeDevopsSettings(raw: unknown, projects: readonly Project[]): DevopsSettings {
  const value = raw && typeof raw === 'object' ? raw as Record<string, unknown> : {}
  return {
    refreshMinutes: DEVOPS_REFRESH_MINUTES.find(minutes => minutes === value.refreshMinutes) ?? 5,
    hiddenProjectIds: sanitizeProjectIds(value.hiddenProjectIds, projects)
  }
}

export const defaultSettings = (): Settings => ({
  version: 2,
  agentStatus: defaultAgentStatus(),
  http: sanitizeHttpSettings(undefined),
  missionAgentAccess: false,
  devops: sanitizeDevopsSettings(undefined, []),
  projects: [],
  recentProjectIds: [],
  spendLimits: {},
  turnChecks: {},
  theme: { id: DEFAULT_THEME_ID, accent: '', image: defaultImage() },
  sidebarCollapsed: false,
  sidebarSort: 'recent',
  sidebarHideEmpty: false,
  railShowEmpty: false,
  dimOtherPanes: false,
  liveActivityMotion: true,
  showRecap: true,
  sleepHiddenTerminals: true,
  shellDrawerHeight: 240,
  notifyLongCommands: true,
  notifyTodoDone: true,
  notifyTodoStuck: true,
  showTerminalImages: true,
  fontLigatures: false,
  readingOnScroll: false,
  limitLineLength: false,
  sessionViews: { claude: DEFAULT_CHAT_VIEW, codex: DEFAULT_CHAT_VIEW, agy: DEFAULT_CHAT_VIEW },
  chatViews: {},
  savedPrompts: [],
  relays: [],
  relayInMenu: true,
  colorSessionsByTag: true,
  sidebarWidth: DEFAULT_SIDEBAR_WIDTH,
  othersCollapsed: false,
  sessionsLayout: 'grid',
  appearance: DEFAULT_APPEARANCE,
  miniWindow: DEFAULT_MINI_WINDOW,
  pullRequests: {},
  desktop: DEFAULT_DESKTOP,
  plantumlJarPath: '',
  trayNoticeShown: false,
  warnUsageLimits: true,
  showAllPorts: false,
  accounts: DEFAULT_ACCOUNT_SETTINGS,
  catchUp: false,
  watchPullRequests: true,
  warnedUsageWindows: {},
  sidePanel: DEFAULT_SIDE_PANEL,
  gridStyle: DEFAULT_GRID_STYLE,
  focusMovesSelected: false,
  companion: DEFAULT_COMPANION,
  sessionInfo: { notifications: true, sound: false },
  onboardingDismissed: false,
  tourSeen: false,
  workspace: { panes: [], focusedIndex: 0 },
  pendingWorktreeSetups: [],
  layouts: [],
  keptSessions: [],
  foldedProjects: [],
  foldedClosedSessions: [],
  filesEditor: 'monaco',
  filesLayout: defaultLayout(),
  filesTabs: {},
  filesTesting: { rerunOnSave: false, coverage: false },
  runCommands: [],
  ticketNotes: {},
  homeLayout: defaultHomeLayout(),
  homeTodos: [],
  homeNotes: {},
  tasks: [],
  scheduledRuns: [],
  queuedPrompts: [],
  queueConcurrency: 2,
  queueAgent: 'claude',
  lastSeenVersion: null,
  autoUpdateCheck: true,
  paletteShortcut: DEFAULT_PALETTE_SHORTCUT,
  fullAccess: defaultFullAccess(),
  agyPath: '',
  remoteAccess: defaultRemoteAccess(),
  highlights: defaultHighlights(),
  recordings: defaultRecordings(),
  reviewDrafts: [],
  presets: [],
  legacyModelCacheCleared: false,
  keybindings: {},
  clipboardHistory: true
})

function sanitizeProjects(value: unknown): Project[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const projects: Project[] = []
  for (const item of value) {
    if (!isRecord(item)) continue
    const folder = asString(item.folder) ?? asString(item.path)
    if (!folder) continue
    const folderName = folder.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? folder
    let id = asString(item.id) ?? makeId()
    if (seen.has(id)) id = makeId()
    seen.add(id)
    const project: Project = {
      id,
      name: asString(item.name) ?? folderName,
      folder,
      defaultAgent: isAgent(item.defaultAgent) ? item.defaultAgent : 'claude'
    }
    if (typeof item.fontSize === 'number') project.fontSize = clampFontSize(item.fontSize)
    if (item.pinned === true) project.pinned = true
    if (typeof item.iconPath === 'string' && item.iconPath.length > 0 && item.iconPath.length <= 1000 && !item.iconPath.includes('\0')) project.iconPath = item.iconPath
    if (item.noIcon === true) project.noIcon = true
    if (isProjectColor(item.color)) project.color = item.color
    if (isRecord(item.worktreeSetup)) {
      const command = item.worktreeSetup.command
      project.worktreeSetup = {
        command: typeof command === 'string' && command.length <= 8000 && !command.includes('\0') ? command : '',
        prompted: item.worktreeSetup.prompted === true
      }
    }
    projects.push(project)
  }
  return projects
}

function sanitizeImage(value: unknown): BackgroundImage {
  const base = defaultImage()
  if (!isRecord(value)) return base
  const path = asString(value.path)
  return {
    enabled: value.enabled === true && path !== null,
    path,
    dim: clampNumber(value.dim, 0, 90, base.dim),
    blur: clampNumber(value.blur, 0, 20, base.blur)
  }
}

function sanitizeTab(value: unknown): SavedTab | null {
  if (!isRecord(value)) return null
  const raw = value.agent ?? value.kind
  const agent: TabAgent = raw === 'shell' ? 'shell' : isAgent(raw) ? raw : 'claude'
  // A tab of a retired agent (Gemini) becomes a fresh Claude tab: its old session id means nothing to Claude.
  const retired = raw !== agent
  const label = asString(value.label)
  const tab: SavedTab = { agent, label: label && !(retired && label === raw) ? label : agent }
  const titleHint = asString(value.titleHint)
  if (titleHint && agent !== 'shell') tab.titleHint = titleHint
  const sessionId = asString(value.sessionId)
  if (sessionId && agent !== 'shell' && !retired) tab.sessionId = sessionId
  if (isAgent(value.from) && agent !== 'shell') tab.from = value.from
  const baseline = sanitizeBaseline(value.baseline)
  if (baseline) tab.baseline = baseline
  const name = typeof value.name === 'string' ? cleanSessionName(value.name) : null
  if (name && agent !== 'shell') tab.name = name
  if (isSessionTag(value.tag) && agent !== 'shell') tab.tag = value.tag
  if (isChatView(value.view) && agent !== 'shell') tab.view = value.view
  return tab
}

function sanitizeSide(value: unknown): { path: string; branch: string } | null {
  if (!isRecord(value)) return null
  const path = asString(value.path)
  const branch = asString(value.branch)
  return path && branch ? { path, branch } : null
}

function sanitizeSides(value: unknown): CompareNames | null {
  if (!isRecord(value)) return null
  const a = sanitizeSide(value.a)
  const b = sanitizeSide(value.b)
  return a && b ? { a, b } : null
}

export const COMPARE_PROMPT_LIMIT = 8000

function sanitizeCompare(value: unknown): CompareLink | null {
  if (!isRecord(value)) return null
  const id = asString(value.id)
  const repo = asString(value.repo)
  if (!id || !repo || (value.slot !== 'a' && value.slot !== 'b')) return null
  const prompt = typeof value.prompt === 'string' ? value.prompt.slice(0, COMPARE_PROMPT_LIMIT) : ''
  return { id, slot: value.slot, prompt, repo, sides: sanitizeSides(value.sides) }
}

function sanitizeWorktree(value: unknown): PaneWorktree | null {
  if (!isRecord(value)) return null
  const repo = asString(value.repo)
  const path = asString(value.path)
  const branch = asString(value.branch)
  const id = value.pullRequestId
  const pullRequestId = typeof id === 'number' && Number.isSafeInteger(id) && id > 0 && id < 1e9 ? id : null
  return repo && path && branch ? { repo, path, branch, ...(pullRequestId ? { pullRequestId } : {}) } : null
}

const isPaneId = (value: unknown): value is string =>
  typeof value === 'string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value)

function sanitizePane(item: unknown): SavedPane | null {
  if (!isRecord(item)) return null
  const projectId = asString(item.projectId)
  if (!projectId) return null
  const tabs = (Array.isArray(item.tabs) ? item.tabs : [])
    .map(sanitizeTab)
    .filter((tab): tab is SavedTab => tab !== null)
  if (tabs.length === 0) return null
  const activeIndex = clampNumber(item.activeIndex, 0, tabs.length - 1, 0)
  const fontSize = clampFontSize(typeof item.fontSize === 'number' ? item.fontSize : DEFAULT_FONT_SIZE)
  const pane: SavedPane = { projectId, tabs, activeIndex: Math.round(activeIndex), fontSize }
  if (isPaneId(item.paneId)) pane.paneId = item.paneId
  const folder = asString(item.folder)
  if (folder) pane.folder = folder
  const compare = sanitizeCompare(item.compare)
  if (compare) pane.compare = compare
  const worktree = sanitizeWorktree(item.worktree)
  if (worktree) pane.worktree = worktree
  if (item.pinned === true) pane.pinned = true
  if (item.starred === true) pane.starred = true
  if (typeof item.relayId === 'string' && /^[\w-]{1,64}$/.test(item.relayId)) pane.relayId = item.relayId
  const care = sanitizeCare(item.care)
  if (care) pane.care = care
  return pane
}

function singlePin(panes: SavedPane[]): SavedPane[] {
  const first = panes.findIndex((pane) => pane.pinned === true)
  return panes.map((pane, index) => {
    if (pane.pinned !== true || index === first) return pane
    const { pinned: _pinned, ...rest } = pane
    return rest
  })
}

function sanitizePanes(value: unknown): SavedPane[] {
  const panes = (Array.isArray(value) ? value : []).map(sanitizePane).filter((pane): pane is SavedPane => pane !== null)
  return singlePin(panes)
}

function focusedIn(value: unknown, count: number): number {
  return Math.round(clampNumber(value, 0, Math.max(0, count - 1), 0))
}

function recoverWorkspacePaneIds(panes: SavedPane[], miniHidden: readonly string[]): SavedPane[] {
  const used = new Set<string>()
  const unique = panes.map((pane) => {
    if (!pane.paneId) return pane
    if (used.has(pane.paneId)) return { ...pane, paneId: undefined }
    used.add(pane.paneId)
    return pane
  })
  // Older workspaces omitted pane IDs. A Mini hide entry can still link one to its saved session.
  const links = miniHidden.map(parseMiniHiddenKey).filter(({ paneId, sessionId }) => isPaneId(paneId) && sessionId && !used.has(paneId))
  const matches = links.map(({ paneId, sessionId }) => ({ paneId, panes: unique.filter((pane) => pane.tabs.some((tab) => tab.sessionId === sessionId)) }))
  return unique.map((pane) => {
    if (pane.paneId) return pane
    const candidates = matches.filter((match) => match.panes.includes(pane))
    const [candidate] = candidates
    if (candidates.length !== 1 || candidate.panes.length !== 1 || links.filter((link) => link.paneId === candidate.paneId).length !== 1) return pane
    return { ...pane, paneId: candidate.paneId }
  })
}

function sanitizeWorkspace(value: unknown, projectIds: Set<string>, miniHidden: readonly string[]): Workspace {
  if (!isRecord(value) || !Array.isArray(value.panes)) return { panes: [], focusedIndex: 0 }
  const panes = recoverWorkspacePaneIds(singlePin(sanitizePanes(value.panes).filter((pane) => projectIds.has(pane.projectId))), miniHidden)
  const workspace: Workspace = { panes, focusedIndex: focusedIn(value.focusedIndex, panes.length) }
  if (typeof value.largeIndex === 'number' && Number.isInteger(value.largeIndex) && value.largeIndex >= 0 && value.largeIndex < panes.length) workspace.largeIndex = value.largeIndex
  if (typeof value.maximizedIndex === 'number' && Number.isInteger(value.maximizedIndex) && value.maximizedIndex >= 0 && value.maximizedIndex < panes.length) workspace.maximizedIndex = value.maximizedIndex
  const splits = sanitizeSplits(value.splits)
  if (splits) workspace.splits = splits
  return workspace
}

export const MAX_LAYOUTS = 50
export const LAYOUT_NAME_MAX = 40

function sanitizeLayouts(value: unknown): SavedLayout[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const layouts: SavedLayout[] = []
  for (const item of value) {
    if (!isRecord(item)) continue
    const name = asString(item.name)?.trim().slice(0, LAYOUT_NAME_MAX)
    const panes = sanitizePanes(item.panes)
    if (!name || panes.length === 0) continue
    let id = asString(item.id) ?? makeId()
    if (seen.has(id)) id = makeId()
    seen.add(id)
    const createdAt = typeof item.createdAt === 'number' && Number.isFinite(item.createdAt) ? item.createdAt : 0
    const layout: SavedLayout = { id, name, createdAt, focusedIndex: focusedIn(item.focusedIndex, panes.length), panes }
    const splits = sanitizeSplits(item.splits)
    if (splits) layout.splits = splits
    layouts.push(layout)
  }
  return layouts.slice(0, MAX_LAYOUTS)
}

function sanitizeFullAccess(value: unknown): FullAccess {
  const defaults = defaultFullAccess()
  if (!isRecord(value)) return defaults
  const pick = (agent: keyof FullAccess): boolean => (typeof value[agent] === 'boolean' ? (value[agent] as boolean) : defaults[agent])
  return { claude: pick('claude'), codex: pick('codex'), agy: pick('agy') }
}

export function clampAwayMinutes(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.min(60, Math.max(1, Math.round(value))) : fallback
}

function sanitizeRemoteAccess(value: unknown): RemoteAccessSettings {
  const defaults = defaultRemoteAccess()
  if (!isRecord(value)) return defaults
  return {
    allowedEmail: typeof value.allowedEmail === 'string' && value.allowedEmail.length <= 254 ? value.allowedEmail : '',
    capabilities: sanitizeCapabilities(value.capabilities, value),
    autoReconnect: typeof value.autoReconnect === 'boolean' ? value.autoReconnect : defaults.autoReconnect,
    notifyLinkChange: typeof value.notifyLinkChange === 'boolean' ? value.notifyLinkChange : defaults.notifyLinkChange,
    approvalsNotify: typeof value.approvalsNotify === 'boolean' ? value.approvalsNotify : defaults.approvalsNotify,
    approvalsOnlyWhenAway: value.approvalsOnlyWhenAway === true,
    approvalsAwayMinutes: clampAwayMinutes(value.approvalsAwayMinutes, defaults.approvalsAwayMinutes),
    approvalsAllowConfigEdits: value.approvalsAllowConfigEdits === true
  }
}

const KEPT_BRANCH_MAX = 200
const KEPT_NOTE_MAX = 120

function sanitizeKeptSessions(value: unknown, projectIds: Set<string>): KeptSession[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const sessions: KeptSession[] = []
  for (const item of value) {
    if (!isRecord(item) || !projectIds.has(String(item.projectId)) || !isAgent(item.agent)) continue
    const sessionId = asString(item.sessionId)
    const title = asString(item.title)
    if (!sessionId || !title) continue
    const key = `${item.agent}:${sessionId}`
    if (seen.has(key)) continue
    seen.add(key)
    const kept: KeptSession = { projectId: String(item.projectId), agent: item.agent, sessionId, title: title.slice(0, SESSION_NAME_MAX), closedAt: clampNumber(item.closedAt, 0, Date.now() + 86_400_000, Date.now()) }
    if (item.renamed === true) kept.renamed = true
    if (isSessionTag(item.tag)) kept.tag = item.tag
    const branch = asString(item.branch)
    if (branch) kept.branch = branch.slice(0, KEPT_BRANCH_MAX)
    const note = asString(item.note)
    if (note) kept.note = note.slice(0, KEPT_NOTE_MAX)
    sessions.push(kept)
  }
  return sessions.slice(-500)
}

function sanitizeTasks(value: unknown, projectIds: Set<string>): ProjectTask[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const tasks: ProjectTask[] = []
  for (const item of value) {
    if (!isRecord(item) || !projectIds.has(String(item.projectId))) continue
    const id = asString(item.id)
    const title = asString(item.title)
    if (!id || !title || seen.has(id)) continue
    seen.add(id)
    const events = (Array.isArray(item.events) ? item.events : []).flatMap((event) => {
      if (!isRecord(event) || (event.kind !== 'note' && event.kind !== 'commit')) return []
      const eventId = asString(event.id)
      const text = asString(event.text)
      return eventId && text ? [{ id: eventId, kind: event.kind as 'note' | 'commit', text: text.slice(0, 500), at: clampNumber(event.at, 0, Date.now() + 86_400_000, Date.now()) }] : []
    }).slice(-300)
    tasks.push({ id, projectId: String(item.projectId), title: title.slice(0, 160), note: typeof item.note === 'string' ? item.note.slice(0, 4000) : '', createdAt: clampNumber(item.createdAt, 0, Date.now() + 86_400_000, Date.now()), sessionKeys: Array.isArray(item.sessionKeys) ? [...new Set(item.sessionKeys.filter((key): key is string => typeof key === 'string' && /^(claude|codex):[^:]+$/.test(key)))].slice(0, 100) : [], events })
  }
  return tasks.slice(0, 300)
}

function sanitizeRunRecords(value: unknown): ScheduleRunRecord[] {
  if (!Array.isArray(value)) return []
  return value.flatMap((item): ScheduleRunRecord[] => {
    if (!isRecord(item) || typeof item.at !== 'number' || !Number.isFinite(item.at)) return []
    return [{ at: item.at, status: item.status === 'failed' ? 'failed' : 'started', ...(typeof item.paneId === 'string' ? { paneId: item.paneId } : {}), ...(typeof item.error === 'string' ? { error: item.error.slice(0, 300) } : {}) }]
  }).slice(0, 20)
}

function sanitizeScheduledRuns(value: unknown, projects: readonly Project[]): ScheduledRun[] {
  if (!Array.isArray(value)) return []
  const ids = new Set(projects.map((project) => project.id))
  return value.flatMap((item): ScheduledRun[] => {
    if (!isRecord(item) || typeof item.id !== 'string' || !ids.has(String(item.projectId)) || !['claude', 'codex'].includes(String(item.agent))) return []
    const prompt = typeof item.prompt === 'string' ? item.prompt.trim().slice(0, 20_000) : ''
    const name = typeof item.name === 'string' ? item.name.trim().slice(0, 120) : ''
    const days = Array.isArray(item.days) ? [...new Set(item.days.filter((day): day is number => Number.isInteger(day) && day >= 0 && day <= 6))] : []
    const hour = clampNumber(item.hour, 0, 23, -1)
    const minute = clampNumber(item.minute, 0, 59, -1)
    const onceAt = typeof item.onceAt === 'number' && Number.isFinite(item.onceAt) ? item.onceAt : undefined
    if (!prompt || !name || (onceAt === undefined && (!days.length || hour < 0))) return []
    return [{ id: item.id, name, projectId: String(item.projectId), agent: item.agent as 'claude' | 'codex', prompt, days, hour, minute, ...(onceAt === undefined ? {} : { onceAt }), worktree: item.worktree !== false, ...(typeof item.lastRunAt === 'number' ? { lastRunAt: item.lastRunAt } : {}), ...(typeof item.lastCheckedAt === 'number' ? { lastCheckedAt: item.lastCheckedAt } : {}), runs: sanitizeRunRecords(item.runs) }]
  }).slice(0, 200)
}

function sanitizeQueuedPrompts(value: unknown, projects: readonly Project[]): QueuedPrompt[] {
  if (!Array.isArray(value)) return []
  const ids = new Set(projects.map((project) => project.id))
  return value.flatMap((item): QueuedPrompt[] => {
    if (!isRecord(item) || typeof item.id !== 'string' || !ids.has(String(item.projectId))) return []
    const state = ['queued', 'running', 'done', 'failed'].includes(String(item.state)) ? item.state as QueuedPrompt['state'] : 'queued'
    return [{ id: item.id, projectId: String(item.projectId), name: typeof item.name === 'string' ? item.name.slice(0, 120) : 'Task', prompt: typeof item.prompt === 'string' ? item.prompt.slice(0, 20_000) : '', ...(item.agent === 'claude' || item.agent === 'codex' ? { agent: item.agent } : {}), state, ...(typeof item.paneId === 'string' ? { paneId: item.paneId } : {}), ...(typeof item.error === 'string' ? { error: item.error.slice(0, 300) } : {}), createdAt: clampNumber(item.createdAt, 0, Date.now() + 86_400_000, Date.now()) }]
  }).slice(0, 500)
}

function sanitizeProjectIds(value: unknown, projects: readonly Project[]): string[] {
  if (!Array.isArray(value)) return []
  const known = new Set(projects.map((p) => p.id))
  return [...new Set(value.filter((id): id is string => typeof id === 'string' && known.has(id)))]
}

export const FILES_TABS_MAX = 100

function sanitizeFilesTabs(value: unknown, projects: readonly Project[]): Record<string, string[]> {
  if (!isRecord(value)) return {}
  const known = new Set(projects.map((p) => p.id))
  const out: Record<string, string[]> = {}
  for (const [id, paths] of Object.entries(value)) {
    const projectId = id.split('|')[0]
    if (!known.has(projectId) || !Array.isArray(paths)) continue
    const list = [...new Set(paths.filter((path): path is string => typeof path === 'string' && path !== '' && path.length <= 500))].slice(0, FILES_TABS_MAX)
    const project = projects.find(project => project.id === projectId)!
    if (list.length > 0) out[id.includes('|') ? id : checkoutTabsKey(id, project.folder)] = list
  }
  return out
}

function sanitizeShortcut(value: unknown): string {
  const binding = typeof value === 'string' ? parseShortcut(value) : null
  return binding ? formatShortcut(binding) : DEFAULT_PALETTE_SHORTCUT
}

export function migrateSettings(raw: unknown): Settings {
  const defaults = defaultSettings()
  if (!isRecord(raw)) return defaults
  const projects = sanitizeProjects(raw.projects)
  const miniWindow = sanitizeMiniWindow(raw.miniWindow)
  const theme = isRecord(raw.theme) ? raw.theme : {}
  const info = isRecord(raw.sessionInfo) ? raw.sessionInfo : {}
  const spendLimits: Settings['spendLimits'] = {}
  if (isRecord(raw.spendLimits)) for (const [id, limit] of Object.entries(raw.spendLimits)) {
    if (projects.some((project) => project.id === id) && isRecord(limit) && typeof limit.amountUsd === 'number' && Number.isFinite(limit.amountUsd) && limit.amountUsd > 0 && (limit.period === 'day' || limit.period === 'week')) spendLimits[id] = { amountUsd: Math.min(1_000_000, limit.amountUsd), period: limit.period }
  }
  return {
    version: 2,
    agentStatus: sanitizeAgentStatus(raw.agentStatus),
    http: sanitizeHttpSettings(raw.http),
    missionAgentAccess: raw.missionAgentAccess === true,
    devops: sanitizeDevopsSettings(raw.devops, projects),
    projects,
    recentProjectIds: sanitizeProjectIds(raw.recentProjectIds, projects).slice(0, 5),
    spendLimits,
    turnChecks: sanitizeTurnChecks(raw.turnChecks, projects.map((project) => project.id)),
    theme: { id: resolveThemeId(asString(theme.id) ?? defaults.theme.id), accent: resolveAccentId(theme.accent), image: sanitizeImage(theme.image) },
    sidebarCollapsed: raw.sidebarCollapsed === true,
    sidebarSort: isSidebarSort(raw.sidebarSort) ? raw.sidebarSort : 'recent',
    sidebarHideEmpty: raw.sidebarHideEmpty === true,
    railShowEmpty: raw.railShowEmpty === true,
    dimOtherPanes: raw.dimOtherPanes === true,
    liveActivityMotion: raw.liveActivityMotion !== false,
    showRecap: raw.showRecap !== false,
    sleepHiddenTerminals: raw.sleepHiddenTerminals !== false,
    shellDrawerHeight: Math.round(clampNumber(raw.shellDrawerHeight, 120, 600, 240)),
    notifyLongCommands: raw.notifyLongCommands !== false,
    notifyTodoDone: raw.notifyTodoDone !== false,
    notifyTodoStuck: raw.notifyTodoStuck !== false,
    showTerminalImages: raw.showTerminalImages !== false,
    fontLigatures: raw.fontLigatures === true,
    readingOnScroll: raw.readingOnScroll === true,
    limitLineLength: raw.limitLineLength === true,
    sessionViews: sanitizeSessionViews(raw.sessionViews, raw.sessionView),
    chatViews: sanitizeChatViews(raw.chatViews),
    savedPrompts: sanitizeSavedPrompts(raw.savedPrompts),
    relays: sanitizeRelays(raw.relays, new Set(projects.map((project) => project.id))),
    relayInMenu: raw.relayInMenu !== false,
    colorSessionsByTag: raw.colorSessionsByTag !== false,
    sidebarWidth: clampSidebarWidth(raw.sidebarWidth),
    othersCollapsed: raw.othersCollapsed === true,
    sessionsLayout: isSessionsLayout(raw.sessionsLayout) ? raw.sessionsLayout : 'grid',
    appearance: sanitizeAppearance(raw.appearance),
    miniWindow,
    pullRequests: sanitizePrSettings(raw.pullRequests, new Set(projects.map((p) => p.id))),
    desktop: sanitizeDesktopSettings(raw.desktop),
    plantumlJarPath: typeof raw.plantumlJarPath === 'string' && raw.plantumlJarPath.length <= 4096 && !/[\x00-\x1f]/.test(raw.plantumlJarPath) ? raw.plantumlJarPath.trim() : '',
    trayNoticeShown: raw.trayNoticeShown === true,
    warnUsageLimits: raw.warnUsageLimits !== false,
    showAllPorts: raw.showAllPorts === true,
    accounts: sanitizeAccountSettings(raw.accounts),
    catchUp: raw.catchUp === true,
    watchPullRequests: raw.watchPullRequests !== false,
    warnedUsageWindows: sanitizeWarnedWindows(raw.warnedUsageWindows),
    sidePanel: sanitizeSidePanel(raw.sidePanel),
    gridStyle: isGridStyle(raw.gridStyle) ? raw.gridStyle : DEFAULT_GRID_STYLE,
    focusMovesSelected: raw.focusMovesSelected === true,
    companion: sanitizeCompanion(raw.companion),
    sessionInfo: {
      notifications: typeof info.notifications === 'boolean' ? info.notifications : defaults.sessionInfo.notifications,
      sound: typeof info.sound === 'boolean' ? info.sound : defaults.sessionInfo.sound
    },
    onboardingDismissed: raw.onboardingDismissed === true,
    // Settings saved before the tour existed belong to people who already know Dawsha: the tour is for new users,
    // and it would otherwise open on top of the What's new dialog right after the update.
    tourSeen: raw.tourSeen === true || (raw.tourSeen === undefined && typeof raw.lastSeenVersion === 'string'),
    workspace: sanitizeWorkspace(raw.workspace, new Set(projects.map((p) => p.id)), miniWindow.hidden),
    pendingWorktreeSetups: sanitizePendingWorktrees(raw.pendingWorktreeSetups),
    layouts: sanitizeLayouts(raw.layouts),
    keptSessions: sanitizeKeptSessions(raw.keptSessions, new Set(projects.map((p) => p.id))),
    foldedProjects: sanitizeProjectIds(raw.foldedProjects, projects),
    foldedClosedSessions: sanitizeProjectIds(raw.foldedClosedSessions, projects),
    filesEditor: raw.filesEditor === 'monaco' ? 'monaco' : raw.filesEditor === 'codemirror' ? 'codemirror' : defaults.filesEditor,
    filesLayout: parseLayout(raw.filesLayout),
    filesTabs: sanitizeFilesTabs(raw.filesTabs, projects),
    filesTesting: { rerunOnSave: (raw.filesTesting as { rerunOnSave?: unknown } | undefined)?.rerunOnSave === true, coverage: (raw.filesTesting as { coverage?: unknown } | undefined)?.coverage === true },
    runCommands: sanitizeRunOverrides(raw.runCommands).filter((entry) => projects.some((project) => project.id === entry.projectId)),
    ticketNotes: sanitizeTicketNotes(raw.ticketNotes),
    homeLayout: sanitizeHomeLayout(raw.homeLayout),
    homeTodos: sanitizeHomeTodos(raw.homeTodos, new Set(projects.map((p) => p.id))),
    homeNotes: sanitizeHomeNotes(raw.homeNotes),
    tasks: sanitizeTasks(raw.tasks, new Set(projects.map((p) => p.id))),
    scheduledRuns: sanitizeScheduledRuns(raw.scheduledRuns, projects),
    queuedPrompts: sanitizeQueuedPrompts(raw.queuedPrompts, projects),
    queueConcurrency: Math.floor(clampNumber(raw.queueConcurrency, 1, 10, 2)),
    queueAgent: raw.queueAgent === 'codex' ? 'codex' : 'claude',
    lastSeenVersion: isVersion(raw.lastSeenVersion) ? raw.lastSeenVersion : null,
    autoUpdateCheck: raw.autoUpdateCheck !== false,
    paletteShortcut: sanitizeShortcut(raw.paletteShortcut),
    fullAccess: sanitizeFullAccess(raw.fullAccess),
    agyPath: typeof raw.agyPath === 'string' && raw.agyPath.length <= 1000 && !/[\r\n\0]/.test(raw.agyPath) ? raw.agyPath.trim() : '',
    remoteAccess: sanitizeRemoteAccess(raw.remoteAccess),
    highlights: sanitizeHighlights(raw.highlights),
    recordings: sanitizeRecordings(raw.recordings),
    reviewDrafts: sanitizeDrafts(raw.reviewDrafts),
    presets: sanitizePresets(raw.presets, new Set(projects.map((p) => p.id))),
    legacyModelCacheCleared: raw.legacyModelCacheCleared === true,
    keybindings: sanitizeKeybindings(raw.keybindings),
    clipboardHistory: raw.clipboardHistory !== false
  }
}
