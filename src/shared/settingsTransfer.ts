import { migrateSettings, MAX_LAYOUTS } from './settingsSchema'
import { isGridStyle } from './gridStyle'
import { isSessionsLayout } from './board'
import { mergeSavedPrompts } from './savedPrompts'
import type { CrewMember, CrewSettings } from './crew'
import type { Project, SavedLayout, Settings } from './types'

export const TRANSFER_APP = 'dawsha'
export const TRANSFER_KIND = 'settings-export'
export const TRANSFER_VERSION = 1
export const TRANSFER_MAX_BYTES = 2 * 1024 * 1024

export const INCLUDED_KEYS = [
  'agentStatus',
  'projects',
  'layouts',
  'highlights',
  'theme',
  // Your own keys for commands: plain text, no ids from this PC.
  'keybindings',
  'paletteShortcut',
  'sessionsLayout',
  'gridStyle',
  'filesEditor',
  'appearance',
  'focusMovesSelected',
  'recordings',
  'crew',
  'sessionInfo',
  'warnUsageLimits',
  'showAllPorts',
  // Only the switching preferences: saved logins live encrypted in userData/accounts and never travel.
  'accounts',
  'catchUp',
  'autoUpdateCheck',
  'sidebarCollapsed',
  'sidebarSort',
  'sidebarHideEmpty',
  'railShowEmpty',
  'dimOtherPanes',
  'liveActivityMotion',
  'showRecap',
  'sleepHiddenTerminals',
  'shellDrawerHeight',
  'notifyLongCommands',
  'notifyTodoDone',
  'notifyTodoStuck',
  'showTerminalImages',
  'fontLigatures',
  'readingOnScroll',
  'limitLineLength',
  'colorSessionsByTag',
  'sidebarWidth',
  'othersCollapsed',
  'sidePanel',
  // Which Home widgets show and how wide: names no project, so it travels.
  'homeLayout',
  // Personal and portable: a prompt carries no ids from this PC.
  'savedPrompts'
] as const satisfies readonly (keyof Settings)[]

export const EXCLUDED_KEYS = [
  'version',
  // HTTP access and trusted environment ids belong to this PC; a shared file must never relax approvals.
  'http',
  // Brief visibility refers to local project IDs.
  'devops',
  'remoteAccess',
  'workspace',
  'pendingWorktreeSetups',
  'miniWindow',
  'pullRequests',
  'watchPullRequests',
  'desktop',
  'trayNoticeShown',
  'warnedUsageWindows',
  'recentProjectIds',
  'keptSessions',
  // Keyed by this PC's project ids, like closed sessions.
  'foldedProjects',
  'foldedClosedSessions',
  'spendLimits',
  'turnChecks',
  'filesLayout',
  'filesTabs',
  'filesTesting',
  'plantumlJarPath',
  'runCommands',
  // Run history points at this PC's panes and projects.
  'crewRuns',
  'crewSchedules',
  // Comments name this PC's folders and sessions.
  'reviewDrafts',
  // Goals point at this PC's projects and panes; the Lead's limits name members of this PC.
  'crewGoals',
  'lead',
  // Keyed by this PC's project ids and branches, like closed sessions.
  'ticketNotes',
  'homeTodos',
  // A work journal stays on the PC it was written on.
  'homeNotes',
  'tasks',
  // Presets name this PC's projects, like run commands.
  'presets',
  // Schedules and queued prompts refer to this PC's project folders and sessions.
  'scheduledRuns',
  'queuedPrompts',
  'queueConcurrency',
  'queueAgent',
  'lastSeenVersion',
  'onboardingDismissed',
  'tourSeen',
  // Tracks this PC's local model cache, so it is never carried to another PC.
  'legacyModelCacheCleared',
  // Whether this PC keeps a copy history.
  'clipboardHistory',
  // Chat or terminal per session, keyed by this PC's session ids; the default view is a per-PC choice too.
  'sessionViews',
  'chatViews',
  // Never carried between PCs: a shared file must not be able to switch agents to skipping permission prompts.
  'fullAccess'
] as const satisfies readonly (keyof Settings)[]

export type IncludedKey = (typeof INCLUDED_KEYS)[number]

export type TransferData = Omit<Pick<Settings, IncludedKey>, 'theme'> & { theme: { id: string; accent?: string } }

export interface TransferEnvelope {
  app: typeof TRANSFER_APP
  kind: typeof TRANSFER_KIND
  version: typeof TRANSFER_VERSION
  exportedAt: string
  appVersion: string
  data: TransferData
}

export type TransferMode = 'merge' | 'replace'

type Raw = Record<string, unknown>

const isRecord = (value: unknown): value is Raw => typeof value === 'object' && value !== null && !Array.isArray(value)

/** A worktree setup command runs on this PC, so it never travels in a shared file. */
function withoutWorktreeSetup(project: Project): Project {
  const { worktreeSetup: _dropped, ...rest } = project
  return rest
}

const themeData = (theme: { id: string; accent?: string }): { id: string; accent?: string } => (theme.accent ? { id: theme.id, accent: theme.accent } : { id: theme.id })

export function buildTransferData(settings: Settings): TransferData {
  const data: Raw = {}
  for (const key of INCLUDED_KEYS) data[key] = settings[key]
  data.theme = themeData(settings.theme)
  data.projects = settings.projects.map(withoutWorktreeSetup)
  return JSON.parse(JSON.stringify(data)) as TransferData
}

export function buildEnvelope(settings: Settings, appVersion: string, now: Date): TransferEnvelope {
  return {
    app: TRANSFER_APP,
    kind: TRANSFER_KIND,
    version: TRANSFER_VERSION,
    exportedAt: now.toISOString(),
    appVersion,
    data: buildTransferData(settings)
  }
}

const pad = (value: number): string => String(value).padStart(2, '0')

export const importDialogOptions = (defaultDir: string) => ({
  title: 'Import settings',
  defaultPath: defaultDir,
  properties: ['openFile' as const],
  filters: [{ name: 'JSON', extensions: ['json'] }]
})

export const transferFileName = (now: Date): string =>
  `dawsha-settings-${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}.json`

export interface ParsedTransfer {
  data: Partial<TransferData>
  appVersion: string
  exportedAt: string
  skipped: number
}

export type ParseResult = { ok: true; transfer: ParsedTransfer } | { ok: false; error: string }

const fail = (error: string): ParseResult => ({ ok: false, error })

const LIST_KEYS = ['projects', 'layouts'] as const
const OBJECT_KEYS = ['highlights', 'theme', 'keybindings', 'recordings', 'sessionInfo', 'crew', 'appearance', 'accounts', 'agentStatus', 'homeLayout'] as const
const BOOLEAN_KEYS = ['autoUpdateCheck', 'sidebarCollapsed', 'sidebarHideEmpty', 'railShowEmpty', 'dimOtherPanes', 'liveActivityMotion', 'showRecap', 'sleepHiddenTerminals', 'limitLineLength', 'notifyLongCommands', 'notifyTodoDone', 'notifyTodoStuck', 'showTerminalImages', 'fontLigatures', 'readingOnScroll', 'colorSessionsByTag', 'othersCollapsed', 'focusMovesSelected', 'warnUsageLimits', 'showAllPorts', 'catchUp'] as const

function checkShapes(data: Raw): string | null {
  if (isRecord(data.agentStatus) && Object.values(data.agentStatus).some(value => typeof value !== 'boolean')) {
    return '"agentStatus" preferences must be true or false.'
  }
  for (const key of LIST_KEYS) {
    if (data[key] === undefined) continue
    if (!Array.isArray(data[key])) return `"${key}" must be a list.`
    if (!(data[key] as unknown[]).every(isRecord)) return `"${key}" contains an entry that is not an object.`
  }
  for (const key of OBJECT_KEYS) {
    if (data[key] !== undefined && !isRecord(data[key])) return `"${key}" must be an object.`
  }
  for (const key of BOOLEAN_KEYS) {
    if (data[key] !== undefined && typeof data[key] !== 'boolean') return `"${key}" must be true or false.`
  }
  if (data.savedPrompts !== undefined && !Array.isArray(data.savedPrompts)) return '"savedPrompts" must be a list.'
  if (data.paletteShortcut !== undefined && typeof data.paletteShortcut !== 'string') return '"paletteShortcut" must be text.'
  if (data.sessionsLayout !== undefined && !isSessionsLayout(data.sessionsLayout)) {
    return '"sessionsLayout" must be grid, board or panel.'
  }
  if (data.gridStyle !== undefined && !isGridStyle(data.gridStyle)) return '"gridStyle" must be focus or tiles.'
  if (data.sidebarWidth !== undefined && (typeof data.sidebarWidth !== 'number' || !Number.isFinite(data.sidebarWidth))) {
    return '"sidebarWidth" must be a number.'
  }
  if (data.shellDrawerHeight !== undefined && (typeof data.shellDrawerHeight !== 'number' || !Number.isFinite(data.shellDrawerHeight))) return '"shellDrawerHeight" must be a number.'
  if (isRecord(data.theme) && typeof data.theme.id !== 'string') return '"theme.id" must be text.'
  return null
}

function countEntries(data: Raw): number {
  return LIST_KEYS.reduce((sum, key) => sum + (Array.isArray(data[key]) ? (data[key] as unknown[]).length : 0), 0)
}

function sanitize(data: Raw): { data: Partial<TransferData>; skipped: number } {
  const present = INCLUDED_KEYS.filter((key) => data[key] !== undefined)
  const clean = migrateSettings(Object.fromEntries(present.map((key) => [key, data[key]])))
  const out: Raw = {}
  for (const key of present) out[key] = key === 'theme' ? themeData(clean.theme) : clean[key]
  return { data: out as Partial<TransferData>, skipped: countEntries(data) - countEntries(out) }
}

export function parseTransfer(text: string, size: number = text.length): ParseResult {
  if (size > TRANSFER_MAX_BYTES) return fail('This file is too large to be a Dawsha settings export (over 2 MB).')
  let raw: unknown
  try {
    raw = JSON.parse(text)
  } catch {
    return fail('This file is not valid JSON.')
  }
  if (!isRecord(raw) || raw.app !== TRANSFER_APP) return fail('This file was not exported by Dawsha.')
  if (raw.kind !== TRANSFER_KIND) return fail('This is a Dawsha file, but not a settings export.')
  if (raw.version !== TRANSFER_VERSION) {
    return fail(`This settings export uses version ${String(raw.version)}, which this Dawsha cannot read. Update Dawsha and try again.`)
  }
  if (!isRecord(raw.data)) return fail('The settings export has no data section.')
  const problem = checkShapes(raw.data)
  if (problem) return fail(`The settings export is damaged: ${problem}`)
  const { data, skipped } = sanitize(raw.data)
  return {
    ok: true,
    transfer: {
      data,
      skipped,
      appVersion: typeof raw.appVersion === 'string' ? raw.appVersion.slice(0, 40) : '',
      exportedAt: typeof raw.exportedAt === 'string' ? raw.exportedAt.slice(0, 40) : ''
    }
  }
}

export function folderKey(folder: string): string {
  const trimmed = folder.trim().replace(/[\\/]+$/, '').replace(/\\/g, '/')
  return /^[a-zA-Z]:/.test(trimmed) || folder.includes('\\') ? trimmed.toLowerCase() : trimmed
}

export interface ImportSummary {
  mode: TransferMode
  projectsTotal: number
  projectsNew: number
  projectsExisting: number
  projectsMissing: number
  layoutsTotal: number
  layoutsNew: number
  skippedLayouts: number
  preferences: string[]
  removedProjects: string[]
  replacedLayouts: number
  fullAccessMembers: string[]
  keepFullAccess: boolean
}

export interface ImportPlan {
  patch: Partial<Settings>
  summary: ImportSummary
}

export interface PlanInput {
  current: Settings
  data: Partial<TransferData>
  mode: TransferMode
  missingFolders: ReadonlySet<string>
  newId: () => string
  keepFullAccess?: boolean
}

const PREFERENCE_LABELS: [keyof TransferData, string][] = [
  ['agentStatus', 'Agent status'],
  ['theme', 'Theme'],
  ['appearance', 'Appearance'],
  ['highlights', 'Highlight rules'],
  ['keybindings', 'Keyboard shortcuts'],
  ['paletteShortcut', 'Palette shortcut'],
  ['sessionsLayout', 'Sessions view'],
  ['gridStyle', 'Sessions grid'],
  ['focusMovesSelected', 'Sessions grid'],
  ['recordings', 'Recording settings'],
  ['crew', 'Crew members'],
  ['sessionInfo', 'Notifications'],
  ['accounts', 'Account switching'],
  ['catchUp', 'Catch-up card'],
  ['autoUpdateCheck', 'Update checks'],
  ['sidebarCollapsed', 'Sidebar'],
  ['sidebarSort', 'Sidebar'],
  ['sidebarHideEmpty', 'Sidebar'],
  ['railShowEmpty', 'Sidebar'],
  ['dimOtherPanes', 'Dim others'],
  ['liveActivityMotion', 'Live activity motion'],
  ['showRecap', 'Session recap'],
  ['sleepHiddenTerminals', 'Sleep hidden terminals'],
  ['shellDrawerHeight', 'Shell drawer height'],
  ['notifyLongCommands', 'Long shell commands'],
  ['notifyTodoDone', 'To-do list done'],
  ['notifyTodoStuck', 'To-do step looks stuck'],
  ['showTerminalImages', 'Show images in the terminal'],
  ['fontLigatures', 'Font ligatures'],
  ['readingOnScroll', 'Reading view on scroll'],
  ['limitLineLength', 'Limit line length in full screen'],
  ['colorSessionsByTag', 'Tag colours'],
  ['sidebarWidth', 'Sidebar'],
  ['sidePanel', 'Side panel'],
  ['othersCollapsed', 'Sidebar'],
  ['savedPrompts', 'Saved prompts']
]

export function preferenceLabels(data: Partial<TransferData>): string[] {
  const labels = PREFERENCE_LABELS.filter(([key]) => data[key] !== undefined).map(([, label]) => label)
  return [...new Set(labels)]
}

/** Members from the file that this PC does not have yet: all of them in Replace, the new ones in Merge. */
function addedMembers(current: CrewSettings, incoming: CrewSettings, mode: TransferMode): CrewMember[] {
  if (mode === 'replace') return incoming.members
  const names = new Set(current.members.map((member) => member.name.trim().toLowerCase()))
  const ids = new Set(current.members.map((member) => member.id))
  return incoming.members.filter((member) => !names.has(member.name.trim().toLowerCase()) && !ids.has(member.id))
}

/** A shared file must not hand out full access; it is kept only when the user ticks the box. */
const limitAccess = (member: CrewMember, keepFullAccess: boolean): CrewMember =>
  member.permissions === 'full' && !keepFullAccess ? { ...member, permissions: 'ask' } : member

const fullAccessNames = (members: CrewMember[]): string[] => members.filter((member) => member.permissions === 'full').map((member) => member.name)

function mergeCrew(current: CrewSettings, incoming: CrewSettings, mode: TransferMode, keepFullAccess: boolean): CrewSettings {
  const added = addedMembers(current, incoming, mode).map((member) => limitAccess(member, keepFullAccess))
  if (mode === 'replace') return { members: added, hidden: incoming.hidden }
  return { members: [...current.members, ...added], hidden: [...new Set([...current.hidden, ...incoming.hidden])] }
}

function preferencePatch(current: Settings, data: Partial<TransferData>, mode: TransferMode, keepFullAccess: boolean): Partial<Settings> {
  const patch: Partial<Settings> = {}
  for (const key of INCLUDED_KEYS) {
    if (key === 'projects' || key === 'layouts' || data[key] === undefined) continue
    if (key === 'theme') patch.theme = { ...current.theme, id: data.theme!.id, accent: data.theme!.accent ?? '' }
    else if (key === 'crew') patch.crew = mergeCrew(current.crew, data.crew!, mode, keepFullAccess)
    else if (key === 'savedPrompts') patch.savedPrompts = mergeSavedPrompts(current.savedPrompts, data.savedPrompts!, mode)
    else Object.assign(patch, { [key]: data[key] })
  }
  return patch
}

function uniqueId(wanted: string, taken: Set<string>, newId: () => string): string {
  let id = wanted
  while (taken.has(id)) id = newId()
  taken.add(id)
  return id
}

interface ProjectOutcome {
  projects: Project[]
  idMap: Map<string, string>
  added: number
  existing: number
  missing: number
}

function planProjects(input: PlanInput): ProjectOutcome {
  const { current, data, mode, missingFolders, newId } = input
  const incoming = data.projects ?? []
  const byFolder = new Map(current.projects.map((project) => [folderKey(project.folder), project]))
  const matchedIds = incoming.flatMap((project) => byFolder.get(folderKey(project.folder))?.id ?? [])
  const taken = new Set<string>(mode === 'merge' ? current.projects.map((p) => p.id) : matchedIds)
  const idMap = new Map<string, string>()
  const kept: Project[] = []
  let added = 0
  let existing = 0
  let missing = 0
  for (const project of incoming) {
    const match = byFolder.get(folderKey(project.folder))
    if (match) {
      idMap.set(project.id, match.id)
      existing += 1
      if (mode === 'replace') kept.push({ ...withoutWorktreeSetup(project), ...(match.worktreeSetup ? { worktreeSetup: match.worktreeSetup } : {}), id: match.id })
      continue
    }
    const id = uniqueId(project.id, taken, newId)
    idMap.set(project.id, id)
    kept.push({ ...withoutWorktreeSetup(project), id })
    added += 1
    if (missingFolders.has(project.folder)) missing += 1
  }
  const projects = mode === 'merge' ? [...current.projects, ...kept] : kept
  return { projects, idMap, added, existing, missing }
}

const nameKey = (name: string): string => name.trim().toLowerCase()

function mapLayout(layout: SavedLayout, idMap: Map<string, string>, id: string): SavedLayout | null {
  const panes = layout.panes.flatMap((pane) => {
    const projectId = idMap.get(pane.projectId)
    return projectId ? [{ ...pane, projectId }] : []
  })
  if (panes.length === 0) return null
  return { ...layout, id, panes, focusedIndex: Math.min(layout.focusedIndex, panes.length - 1) }
}

function planLayouts(input: PlanInput, idMap: Map<string, string>): { layouts: SavedLayout[]; added: number; skipped: number } {
  const incoming = input.data.layouts ?? []
  const base = input.mode === 'merge' ? input.current.layouts : []
  const taken = new Set(base.map((l) => l.id))
  const seen = new Set(base.map((l) => nameKey(l.name)))
  const added: SavedLayout[] = []
  let skipped = 0
  for (const layout of incoming) {
    if (seen.has(nameKey(layout.name))) continue
    const mapped = mapLayout(layout, idMap, layout.id)
    if (!mapped) {
      skipped += 1
      continue
    }
    seen.add(nameKey(layout.name))
    added.push({ ...mapped, id: uniqueId(mapped.id, taken, input.newId) })
  }
  return { layouts: [...base, ...added].slice(0, MAX_LAYOUTS), added: added.length, skipped }
}

export function planImport(input: PlanInput): ImportPlan {
  const { current, data, mode } = input
  const keepFullAccess = input.keepFullAccess ?? false
  const patch = preferencePatch(current, data, mode, keepFullAccess)
  const outcome = planProjects(input)
  const layouts = planLayouts(input, outcome.idMap)
  const touchesProjects = data.projects !== undefined
  if (touchesProjects) patch.projects = outcome.projects
  if (data.layouts !== undefined || (mode === 'replace' && touchesProjects)) patch.layouts = layouts.layouts
  const keptIds = new Set(outcome.projects.map((p) => p.id))
  const removedProjects = mode === 'replace' ? current.projects.filter((p) => !keptIds.has(p.id)).map((p) => p.name) : []
  return {
    patch,
    summary: {
      mode,
      projectsTotal: data.projects?.length ?? 0,
      projectsNew: outcome.added,
      projectsExisting: outcome.existing,
      projectsMissing: outcome.missing,
      layoutsTotal: data.layouts?.length ?? 0,
      layoutsNew: layouts.added,
      skippedLayouts: layouts.skipped,
      preferences: preferenceLabels(data),
      removedProjects,
      replacedLayouts: mode === 'replace' ? current.layouts.length : 0,
      fullAccessMembers: data.crew ? fullAccessNames(addedMembers(current.crew, data.crew, mode)) : [],
      keepFullAccess
    }
  }
}

function fullAccessLine(summary: ImportSummary): string {
  const names = summary.fullAccessMembers.join(', ')
  return summary.keepFullAccess
    ? `Keeping full access for ${names}`
    : `Full access for ${names} will be set to ask. Tick "Keep full access for these agents" to keep it.`
}

const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`

export function previewLines(summary: ImportSummary): string[] {
  const lines: string[] = []
  if (summary.projectsTotal > 0) {
    const detail = ` (${summary.projectsNew} new, ${summary.projectsExisting} already here)`
    lines.push(`${plural(summary.projectsTotal, 'project')}${detail}`)
    if (summary.projectsMissing > 0) {
      lines.push(`${plural(summary.projectsMissing, 'folder')} not found on this PC, shown as Missing until you point them at a new folder`)
    }
  }
  if (summary.layoutsTotal > 0) lines.push(`${plural(summary.layoutsTotal, 'layout')} (${summary.layoutsNew} new)`)
  if (summary.preferences.length > 0) lines.push(`Preferences: ${summary.preferences.join(', ')}`)
  if (summary.fullAccessMembers.length > 0) lines.push(fullAccessLine(summary))
  return lines
}

export function replaceWarning(summary: ImportSummary, openSessions: number): string {
  const parts = [
    plural(summary.removedProjects.length, 'project') + (summary.removedProjects.length > 0 ? ` (${summary.removedProjects.slice(0, 5).join(', ')}${summary.removedProjects.length > 5 ? ', …' : ''})` : ''),
    plural(summary.replacedLayouts, 'layout')
  ]
  const closing = openSessions > 0 ? ` ${plural(openSessions, 'open session')} in removed projects will be closed.` : ''
  const access = summary.fullAccessMembers.length > 0 ? ` ${fullAccessLine(summary)}.` : ''
  return `This replaces your current projects and layouts with the ones in the file. Not in the file and removed: ${parts.join(', ')}.${closing}${access} Folders on disk are not touched. This cannot be undone.`
}

/** The Replace button names what it removes, as the warning above it does. */
export function replaceConfirmLabel(summary: ImportSummary): string {
  return `Replace and remove ${plural(summary.removedProjects.length, 'project')}, ${plural(summary.replacedLayouts, 'layout')}`
}

export function importToastText(summary: ImportSummary): string {
  const parts: string[] = []
  if (summary.projectsTotal > 0) parts.push(plural(summary.projectsNew + (summary.mode === 'replace' ? summary.projectsExisting : 0), 'project'))
  if (summary.layoutsNew > 0) parts.push(plural(summary.layoutsNew, 'layout'))
  const preferences = summary.preferences.length > 0
  const base = parts.length > 0 ? `Imported ${parts.join(', ')}${preferences ? ' and preferences' : ''}.` : preferences ? 'Imported preferences.' : 'Nothing new to import.'
  return summary.projectsMissing > 0 ? `${base} ${plural(summary.projectsMissing, 'project folder')} not found on this PC.` : base
}

export type SettingsExportResult =
  | { status: 'saved'; path: string }
  | { status: 'cancelled' }
  | { status: 'error'; message: string }

export type SettingsImportRead =
  | { status: 'ok'; path: string; transfer: ParsedTransfer }
  | { status: 'cancelled' }
  | { status: 'error'; message: string; path?: string }
