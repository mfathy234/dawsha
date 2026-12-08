import { matchCodexSessions } from '../shared/codexSession'
import type { SyncCounts } from '../shared/gitBranches'
import type { Attention } from '../shared/attention'
import { matchSessions, sessionDisplayName, sessionStatus, sessionWaiting } from '../shared/sessionMatch'
import { resolveSessionTitle, uniqueSessionTitles } from '../shared/sessionTitle'
import { opsModelLabel, runningFamilies, type OpsSnapshot } from '../shared/opsFeed'
import type { ProcessActivity } from '../shared/processActivity'
import { sumProcessMemory } from '../shared/paneMemory'
import { matchGeminiSessions, ptyStatus } from '../shared/geminiSession'
import { formatDuration, sessionUsage } from '../shared/sessionCost'
import { autoTag, autoTagSource, type SessionTag } from '../shared/sessionTags'
import { pickWorkFolder } from '../shared/workFolder'
import type { CrewIdentity } from '../shared/crew'
import type { AvatarState } from '../shared/crewLive'
import { activityDetection, lastOutputAt } from './ptyActivity'
import { sessionActivityStatus } from '../shared/sessionState'
import type { CodexSession, GeminiSession, GitChanges, ModelFamily, Project, RateLimitWindow, SessionFile, StatusInfo, TabAgent } from '../shared/types'
import { folderOfPane, projectById, type AppState, type PaneState, type TermState } from './state'

export type PaneStatus = 'busy' | 'idle' | 'exited'

export interface TabView {
  id: string
  label: string
  fullTitle?: string
  active: boolean
  exited: boolean
  agent: TabAgent
}

export interface PaneInfo {
  agent: TabAgent
  model: { label: string; family: ModelFamily } | null
  contextPercent: number | null
  contextTokens: number | null
  contextWindow: number | null
  limits: RateLimitWindow[]
  /** When the limit windows above were reported; null with no windows. */
  limitsAt: number | null
  costUsd: number | null
  elapsed: string | null
  tokens: number | null
  ageMs: number | null
  changes: GitChanges | null
  ops: PaneOpsInfo | null
  geminiTools: { name: string; at: number }[]
  memoryBytes: number | null
}

const LIMIT_FRESH_MS = 30 * 60_000

export function paneLimitReading(tab: TermState, live: StatusInfo | null, snapshot: OpsSnapshot | null, now: number): { at: number; windows: RateLimitWindow[] } | null {
  if (tab.agent !== 'claude' || tab.status === 'exited') return null
  const sources = [
    live && now - live.receivedAt <= LIMIT_FRESH_MS ? { at: live.receivedAt, windows: live.rateLimits } : null,
    snapshot && !snapshot.ended && now - snapshot.updatedAt <= LIMIT_FRESH_MS ? { at: snapshot.updatedAt, windows: snapshot.limits } : null
  ].filter((source): source is { at: number; windows: RateLimitWindow[] } => source !== null && source.windows.length > 0)
  return sources.sort((a, b) => b.at - a.at)[0] ?? null
}

export const paneLimits = (tab: TermState, live: StatusInfo | null, snapshot: OpsSnapshot | null, now: number): RateLimitWindow[] =>
  paneLimitReading(tab, live, snapshot, now)?.windows ?? []

export interface PaneOpsInfo {
  plan: { done: number; total: number } | null
  running: ModelFamily[]
}

export interface PaneView {
  pane: PaneState
  project: Project | undefined
  index: number
  title: string
  fullTitle?: string
  renameTitle?: string
  named: boolean
  tag: SessionTag | null
  tagAuto: 'branch' | 'conversation' | null
  agent: TabAgent
  status: PaneStatus
  branch: string | null
  sync: SyncCounts | null
  tabs: TabView[]
  activeExited: boolean
  primaryTabId: string
  fileWaiting: boolean
  attention: Attention
  /** The session finished while the owner was not looking and has not been viewed since. */
  unread: boolean
  snoozed: boolean
  info: PaneInfo
  snapshot: OpsSnapshot | null
  activity: ProcessActivity[]
  opsLive: boolean
  live: StatusInfo | null
  detailsOpen: boolean
  timelineOpen: boolean
  /** The crew member this pane runs as, with the live state of its avatar. */
  crew: { identity: CrewIdentity; state: AvatarState } | null
  now: number
}

interface Matches {
  claude: Map<string, SessionFile>
  codex: Map<string, CodexSession>
  gemini: Map<string, GeminiSession>
}

function liveTabs(state: AppState, agent: TabAgent) {
  return state.panes.flatMap((pane) => {
    const cwd = folderOfPane(state, pane)
    if (!cwd) return []
    return pane.tabs
      .filter((tab) => tab.agent === agent && tab.status !== 'exited')
      .map((tab) => ({ tab, cwd }))
  })
}

// State is replaced, never mutated, so one match per state object is safe to reuse. Terminal link
// hover and the git polling loops ask for a pane's work folder far more often than state changes.
const matchCache = new WeakMap<AppState, Matches>()

export function matchAll(state: AppState): Matches {
  const cached = matchCache.get(state)
  if (cached) return cached
  const matches = computeMatches(state)
  matchCache.set(state, matches)
  return matches
}

function computeMatches(state: AppState): Matches {
  const claudeRefs = liveTabs(state, 'claude').map(({ tab, cwd }) => ({
    id: tab.id,
    pid: tab.pid,
    cwd,
    startedAt: tab.startedAt
  }))
  const codexRefs = liveTabs(state, 'codex').map(({ tab, cwd }) => ({
    id: tab.id,
    cwd,
    startedAt: tab.startedAt,
    sessionId: tab.sessionId
  }))
  const geminiRefs = liveTabs(state, 'gemini').map(({ tab }) => ({ id: tab.id, sessionId: tab.sessionId }))
  return {
    claude: matchSessions(claudeRefs, state.sessions),
    codex: matchCodexSessions(codexRefs, state.codexSessions),
    gemini: matchGeminiSessions(geminiRefs, state.geminiSessions)
  }
}

export function primaryTab(pane: PaneState): TermState {
  const active = pane.tabs.find((t) => t.id === pane.activeTabId) ?? pane.tabs[0]
  if (active.agent !== 'shell') return active
  return pane.tabs.find((t) => t.agent !== 'shell') ?? active
}

/** The pane's working folder, following its agent into a worktree when the agent reports one. */
export function workFolderOfPane(state: AppState, pane: PaneState, matches: Matches = matchAll(state)): string | null {
  const base = folderOfPane(state, pane)
  const tab = primaryTab(pane)
  if (tab.status === 'exited') return base
  const liveCwd =
    tab.agent === 'claude'
      ? (liveStatusFor(state, tab, matches)?.cwd ?? matches.claude.get(tab.id)?.cwd)
      : tab.agent === 'codex'
        ? matches.codex.get(tab.id)?.cwd
        : null
  return pickWorkFolder(base, liveCwd)
}

function nameOf(tab: TermState, matches: Matches): string | null {
  if (tab.agent === 'claude') return sessionDisplayName(matches.claude.get(tab.id))
  if (tab.agent === 'codex') return matches.codex.get(tab.id)?.name?.trim() || null
  if (tab.agent === 'gemini') return matches.gemini.get(tab.id)?.name?.trim() || null
  return null
}

function statusOf(tab: TermState, matches: Matches, now: number): PaneStatus {
  if (tab.status === 'exited') return 'exited'
  if (sessionActivityStatus('idle', activityDetection(tab.id, tab.agent)?.state) === 'busy') return 'busy'
  if (tab.agent === 'claude') return sessionStatus(matches.claude.get(tab.id)) ?? 'idle'
  if (tab.agent === 'codex') return matches.codex.get(tab.id)?.status ?? 'idle'
  if (tab.agent === 'gemini') return ptyStatus(lastOutputAt(tab.id), now)
  return 'idle'
}

function tabTitle(tab: TermState, matches: Matches, index: number, fallback?: string) {
  const session = tab.agent === 'claude' ? matches.claude.get(tab.id) : tab.agent === 'codex' ? matches.codex.get(tab.id) : tab.agent === 'gemini' ? matches.gemini.get(tab.id) : undefined
  return resolveSessionTitle({ name: session?.name ?? nameOf(tab, matches) ?? tab.titleHint, nameSource: session?.nameSource,
    firstPrompt: session?.firstPrompt, renamed: tab.name, agent: tab.agent, fallback, index })
}

function titleFor(pane: PaneState, matches: Matches, index: number, project: Project | undefined) {
  const ordered = [primaryTab(pane), ...pane.tabs].filter((t) => t.agent !== 'shell')
  const own = ordered.find((t) => t.name)
  if (own?.name) return tabTitle(own, matches, index)
  for (const tab of ordered) {
    const title = tabTitle(tab, matches, index)
    if (title.named) return title
  }
  return tabTitle(primaryTab(pane), matches, index, project?.name ?? 'Session')
}

function ageSince(now: number, ...times: (number | undefined)[]): number | null {
  const known = times.filter((t): t is number => typeof t === 'number')
  return known.length === 0 ? null : Math.max(0, now - Math.max(...known))
}

export function opsSnapshotFor(state: AppState, tab: TermState, matches: Matches): OpsSnapshot | null {
  if (tab.agent !== 'claude') return null
  const session = matches.claude.get(tab.id)
  return (
    (session ? state.opsInfo[session.sessionId] : undefined) ?? (tab.sessionId ? state.opsInfo[tab.sessionId] : undefined) ?? null
  )
}

export function trackedSessionIds(state: AppState): string[] {
  const matches = matchAll(state)
  const ids = new Set<string>()
  for (const pane of state.panes) {
    for (const tab of pane.tabs) {
      if (tab.agent !== 'claude') continue
      if (tab.sessionId) ids.add(tab.sessionId)
      const matched = matches.claude.get(tab.id)
      if (matched) ids.add(matched.sessionId)
    }
  }
  return [...ids].sort()
}

function liveStatusFor(state: AppState, tab: TermState, matches: Matches): StatusInfo | null {
  if (tab.agent !== 'claude' || !state.bridge.installed) return null
  const session = matches.claude.get(tab.id)
  return session ? (state.statusInfo[session.sessionId] ?? null) : null
}

function opsInfoFor(snapshot: OpsSnapshot | null, live: boolean): PaneOpsInfo | null {
  if (!snapshot || !live) return null
  return {
    plan: snapshot.plan ? { done: snapshot.plan.done, total: snapshot.plan.total } : null,
    running: runningFamilies(snapshot)
  }
}

function claudeInfo(
  state: AppState,
  tab: TermState,
  matches: Matches,
  base: PaneInfo,
  snapshot: OpsSnapshot | null,
  opsLive: boolean
): PaneInfo {
  const session = matches.claude.get(tab.id)
  const live = liveStatusFor(state, tab, matches)
  const opsModel = snapshot?.model ? { label: opsModelLabel(snapshot.model) ?? snapshot.model, family: snapshot.family } : null
  const liveModel = live?.modelName ? { label: live.modelName, family: live.family } : null
  const known = live || snapshot
  return {
    ...base,
    model: opsModel ?? liveModel,
    contextPercent: snapshot?.context?.percent ?? live?.contextPercent ?? null,
    contextTokens: snapshot?.context?.tokens ?? null,
    contextWindow: snapshot?.context?.window ?? null,
    limits: paneLimits(tab, live, snapshot, state.now),
    limitsAt: paneLimitReading(tab, live, snapshot, state.now)?.at ?? null,
    costUsd: live?.costUsd ?? null,
    ageMs: known ? ageSince(state.now, live?.receivedAt, snapshot?.updatedAt, session?.updatedAt) : null,
    ops: opsInfoFor(snapshot, opsLive)
  }
}

export function sessionIdOf(tab: TermState, matches: Matches): string | null {
  const matched =
    tab.agent === 'claude'
      ? matches.claude.get(tab.id)?.sessionId
      : tab.agent === 'codex'
        ? matches.codex.get(tab.id)?.sessionId
        : tab.agent === 'gemini'
          ? matches.gemini.get(tab.id)?.sessionId
          : undefined
  return matched ?? tab.sessionId ?? null
}

function withUsage(state: AppState, tab: TermState, matches: Matches, info: PaneInfo): PaneInfo {
  if (tab.agent === 'shell') return info
  const id = sessionIdOf(tab, matches)
  const usage = sessionUsage(id ? state.usage.sessions[id] : undefined, tab.agent === 'claude' ? info.costUsd : null)
  return {
    ...info,
    elapsed: tab.status === 'exited' ? null : formatDuration(state.now - tab.startedAt),
    tokens: usage && usage.tokens > 0 ? usage.tokens : null,
    costUsd: tab.agent === 'claude' ? (usage?.costUsd ?? null) : null
  }
}

function baseInfoFor(
  state: AppState,
  tab: TermState,
  matches: Matches,
  folder: string | null,
  snapshot: OpsSnapshot | null,
  opsLive: boolean
): PaneInfo {
  const changes = folder ? (state.gitChanges[folder] ?? null) : null
  const memoryBytes = sumProcessMemory((state.processActivity[tab.id] ?? []).filter((process) => process.alive).map((process) => ({ tabId: tab.id, bytes: process.memoryBytes })))[tab.id] ?? null
  const empty: PaneInfo = { agent: tab.agent, model: null, contextPercent: null, contextTokens: null, contextWindow: null, limits: [], limitsAt: null, costUsd: null, elapsed: null, tokens: null, ageMs: null, changes, ops: null, geminiTools: [], memoryBytes }
  if (tab.agent === 'claude') return claudeInfo(state, tab, matches, empty, snapshot, opsLive)
  if (tab.agent === 'codex') {
    const session = matches.codex.get(tab.id)
    return {
      ...empty,
      model: session?.model ? { label: session.model, family: 'codex' } : null,
      contextPercent: session?.contextPercent ?? null,
      ageMs: session ? ageSince(state.now, session.updatedAt) : null
    }
  }
  if (tab.agent === 'gemini') {
    const session = matches.gemini.get(tab.id)
    return {
      ...empty,
      model: session?.model ? { label: session.model, family: 'gemini' } : null,
      ageMs: session ? ageSince(state.now, session.updatedAt) : null,
      geminiTools: session?.recentTools ?? []
    }
  }
  return empty
}

function infoFor(
  state: AppState,
  tab: TermState,
  matches: Matches,
  folder: string | null,
  snapshot: OpsSnapshot | null,
  opsLive: boolean
): PaneInfo {
  return withUsage(state, tab, matches, baseInfoFor(state, tab, matches, folder, snapshot, opsLive))
}

/** An unread session still reads as done after a restart, when the live attention memory is empty. */
const heldAttention = (attention: Attention, unread: boolean): Attention => (attention === 'none' && unread ? 'done' : attention)

export function derivePanes(state: AppState): PaneView[] {
  const matches = matchAll(state)
  const titles = state.panes.map((pane, index) => titleFor(pane, matches, index + 1, projectById(state, pane.projectId)))
  const unique = uniqueSessionTitles(titles.map((title, index) => {
    const tab = primaryTab(state.panes[index])
    return { ...title, projectId: state.panes[index].projectId, fallback: !title.named, order: tab ? [tab.startedAt, tab.id] as const : undefined }
  }))
  return state.panes.map((pane, index) => {
    const project = projectById(state, pane.projectId)
    const folder = workFolderOfPane(state, pane, matches)
    const primary = primaryTab(pane)
    const { named, fullTitle, renameText } = titles[index]
    const title = unique[index]
    const active = pane.tabs.find((t) => t.id === pane.activeTabId) ?? pane.tabs[0]
    const status = statusOf(primary, matches, state.now)
    const snapshot = opsSnapshotFor(state, primary, matches)
    const opsLive = snapshot !== null && !snapshot.ended && status !== 'exited'
    const branch = folder ? (state.branches[folder] ?? null) : null
    const tagAuto = primary.tag ? null : autoTagSource(branch, named ? title : '')
    const identity = (primary.crew ?? pane.tabs.find((t) => t.crew)?.crew) ?? null
    return {
      pane,
      project,
      index,
      title,
      fullTitle,
      renameTitle: renameText,
      named,
      tag: primary.tag ?? autoTag(branch, named ? title : ''),
      tagAuto,
      agent: primary.agent,
      status,
      snapshot,
      activity: primary.status === 'exited' ? [] : (state.processActivity[primary.id] ?? []),
      opsLive,
      live: liveStatusFor(state, primary, matches),
      now: state.now,
      crew: identity ? { identity, state: state.crewStates[pane.id] ?? 'idle' } : null,
      detailsOpen: state.detailsPaneId === pane.id,
      timelineOpen: state.timelinePaneId === pane.id && state.maximizedId === pane.id,
      branch,
      sync: folder ? (state.gitSync[folder] ?? null) : null,
      activeExited: active.status === 'exited',
      primaryTabId: primary.id,
      fileWaiting: primary.agent === 'claude' && sessionWaiting(matches.claude.get(primary.id)),
      attention: heldAttention(state.attention[pane.id] ?? 'none', pane.care?.unread === true),
      unread: pane.care?.unread === true,
      snoozed: pane.care?.snooze !== undefined,
      info: infoFor(state, primary, matches, folder, snapshot, opsLive),
      tabs: pane.tabs.map((tab) => ({
        id: tab.id,
        agent: tab.agent,
        active: tab.id === active.id,
        exited: tab.status === 'exited',
        label: tab.agent === 'shell' ? tab.label : tab.id === primary.id && named ? title : tabTitle(tab, matches, index + 1, tab.label).title,
        fullTitle: tab.agent === 'shell' ? tab.label : tabTitle(tab, matches, index + 1, tab.label).fullTitle
      }))
    }
  })
}

