import type { InventoryAgent } from './chatInventory'
import type { MiniWindowSettings } from './appearance'
import { detectPermissionPrompt, parsePermissionDetail, permissionPromptText } from './permissionPrompt'
import { cleanText } from './remoteChat'
import { currentStepText, doneLine, filesLabel, MINI_SEND_MAX, nowLine, usageLine, type MiniChanges, type MiniLogRead, type MiniStep } from './miniDetail'
import { MINI_START_MAX, isAgentKind, type MiniStartOptions } from './miniStart'
import { outputLines } from './recap'
import { miniWaiting, type MiniWaiting } from './miniWaiting'
import { needsAsk } from './sessionLine'
import { sessionState, SESSION_STATE_LABELS, type SessionStateInput, type SessionState } from './sessionState'
import type { CompanionAccessory, CompanionMood, CompanionPalette } from './companion'
import type { AgentKind, TabAgent } from './types'

export const MINI_IPC = {
  toggle: 'mini:toggle', publish: 'mini:publish', snapshot: 'mini:snapshot', get: 'mini:get',
  action: 'mini:action', resize: 'mini:resize', visibility: 'mini:visibility', bounds: 'mini:bounds', plans: 'mini:plans', pip: 'mini:pip'
} as const

export type MiniBounds = NonNullable<MiniWindowSettings['bounds']>
export interface MiniSessionInput extends SessionStateInput {
  paneId: string
  agent: TabAgent
  title: string
  project: string
  tail: string
  recap: string
  tool: string
  idleFor: string
  changed: number | null
  todos: readonly MiniStep[]
  plan?: { done: number; total: number; current: string } | null
  /** How long the session has been in its state, as spanShort says it. */
  elapsed?: string
  asked?: string
  reply?: readonly string[]
  changes?: MiniChanges | null
  context?: number | null
  costUsd?: number | null
  /** Set for a short while after a run of work finished: how long it took. */
  moment?: { took: string } | null
  /** The session's pull request, as "PR #34: checks running". */
  pr?: string
  /** It finished while the owner was not looking and has not been viewed since. */
  unread?: boolean
  /** Set when the pane is a relay chat: the agent holding it and the agents it could switch to. */
  relay?: MiniRelay | null
}

export interface MiniRelay { active: AgentKind; others: AgentKind[] }

export interface MiniSession {
  paneId: string
  agent: TabAgent
  title: string
  project: string
  state: SessionState
  line: string
  /** What the agent is doing right now, in words. */
  now: string
  asked: string
  reply: string[]
  changes: MiniChanges | null
  usage: string
  /** Work just finished: the card offers Review for a while. */
  fresh: boolean
  tail: string[]
  permission: { command: string; prompt: string } | null
  /** What a needs-you session waits on when it is not an approval: a picker, a menu or a question. */
  waiting: MiniWaiting | null
  unread: boolean
  relay: MiniRelay | null
  plan: { done: number; total: number; current: string; items: readonly MiniStep[] } | null
}

/** Pip as the Mini window draws it: the owner's palette and accessory, and the mood the sessions give. Null when the companion is off. */
export interface MiniPip { palette: CompanionPalette; accessory: CompanionAccessory; mood: CompanionMood }

export interface MiniSnapshot {
  sessions: MiniSession[]
  folded: boolean
  /** One line per session. */
  compact: boolean
  /** The Idle group is open. */
  idleOpen: boolean
  pip: MiniPip | null
  sound: boolean
  /** What the start form offers. */
  start: MiniStartOptions
  /** Sessions the owner hid from the list. */
  hiddenCount: number
  /** Computed theme tokens from the main renderer, including the selected tone. */
  theme: Record<string, string>
  kind: string
}

export type MiniAction =
  | { kind: 'open'; paneId: string }
  | { kind: 'answer'; paneId: string; allow: boolean; prompt: string }
  | { kind: 'review'; paneId: string }
  | { kind: 'send'; paneId: string; text: string }
  | { kind: 'hide'; paneId: string }
  | { kind: 'start'; projectId: string; agent: AgentKind; text: string }
  | { kind: 'switch'; paneId: string; agent: AgentKind }
  | { kind: 'fold' | 'sound' | 'close' | 'new' | 'unhide' | 'compact' | 'idle' }

export interface MiniApi {
  get(): Promise<MiniSnapshot | null>
  onSnapshot(listener: (snapshot: MiniSnapshot) => void): () => void
  action(action: MiniAction): void
  resize(height: number): void
}

export interface MiniHostApi {
  toggle(): void
  publish(snapshot: MiniSnapshot): void
  onAction(listener: (action: MiniAction) => void): () => void
  onVisibility(listener: (visible: boolean) => void): () => void
  onBounds(listener: (bounds: MiniBounds) => void): () => void
  plans(requests: MiniPlanRequest[]): Promise<Record<string, MiniLogRead>>
  /** What Pip's face in the tray icon shows; null while the companion is off. */
  pip(message: import('./trayPip').TrayPipMessage | null): void
}

export interface MiniPlanRequest { paneId: string; agent: InventoryAgent; sessionId: string; folder: string }

export function isMiniAction(value: unknown): value is MiniAction {
  if (!value || typeof value !== 'object') return false
  const a = value as Record<string, unknown>
  if (['fold', 'sound', 'close', 'new', 'unhide', 'compact', 'idle'].includes(String(a.kind))) return Object.keys(a).length === 1
  if (a.kind === 'start') {
    return typeof a.projectId === 'string' && a.projectId.length > 0 && a.projectId.length <= 128 && isAgentKind(a.agent) &&
      typeof a.text === 'string' && a.text.length <= MINI_START_MAX && Object.keys(a).length === 4
  }
  if (typeof a.paneId !== 'string' || a.paneId.length < 1 || a.paneId.length > 128) return false
  if (a.kind === 'open' || a.kind === 'review' || a.kind === 'hide') return Object.keys(a).length === 2
  if (a.kind === 'switch') return isAgentKind(a.agent) && Object.keys(a).length === 3
  if (a.kind === 'send') return typeof a.text === 'string' && a.text.trim().length > 0 && a.text.length <= MINI_SEND_MAX && Object.keys(a).length === 3
  return a.kind === 'answer' && typeof a.allow === 'boolean' && typeof a.prompt === 'string' && a.prompt.length <= 12000 && Object.keys(a).length === 4
}

/** Reuses the phone's text limits and the desktop's permission parser and state resolver. */
export function miniStateOf(input: SessionStateInput & { tail: string; agent?: TabAgent }): { state: SessionState; waiting: boolean } {
  // The main sidebar acknowledges its focused pane; Mini must still show its live request.
  const waiting = input.status !== 'exited' && detectPermissionPrompt(input.tail, input.agent)
  return { state: sessionState({ ...input, attention: waiting ? 'needs' : input.attention }), waiting }
}

export function miniSession(input: MiniSessionInput): MiniSession {
  const { state, waiting: asking } = miniStateOf(input)
  const detail = parsePermissionDetail(input.tail)
  const waiting = state === 'needs' && !asking ? miniWaiting(input.tail, input.reply ?? []) : null
  const ask = needsAsk(detail, permissionPromptText(input.tail)) || (waiting?.question ?? '')
  const items: MiniStep[] = input.todos.slice(0, 60).map(({ text, status, active }) =>
    ({ text: cleanText(text, 240), status, ...(active ? { active: cleanText(active, 240) } : {}) }))
  const progress = items.length ? {
    done: items.filter(todo => todo.status === 'completed').length,
    total: items.length,
    current: currentStepText(items)
  } : input.plan
  const changed = input.changed ?? 0
  const pr = input.pr ?? ''
  const base = state === 'needs' ? ask || 'Needs you'
    : state === 'done' ? input.moment ? doneLine(input.moment.took, changed) : `Done${changed > 0 ? `, ${filesLabel(changed)} changed` : ''}`
      : state === 'idle' ? `Idle${input.idleFor ? ` ${input.idleFor}` : ''}`
        : state === 'exited' ? 'Exited' : input.recap || input.tool || progress?.current || SESSION_STATE_LABELS[state]
  const line = pr !== '' && state === 'done' ? `${base}, ${pr}` : pr !== '' && state === 'idle' ? pr : base
  return {
    paneId: input.paneId, agent: input.agent,
    title: cleanText(input.title, 240), project: cleanText(input.project, 160), state, line: cleanText(line, 320),
    now: cleanText(nowLine({ state, ask, tool: input.tool, step: progress?.current ?? '', elapsed: input.elapsed ?? '' }), 320),
    asked: cleanText(input.asked ?? '', 420), reply: (input.reply ?? []).slice(0, 3).map(text => cleanText(text, 220)),
    changes: input.changes && input.changes.files > 0 ? input.changes : null,
    usage: usageLine(input.context ?? null, input.costUsd ?? null), fresh: !!input.moment && changed > 0,
    tail: outputLines(input.tail, 3).map(line => cleanText(line, 600)),
    permission: asking ? { command: cleanText(detail.target, 2000), prompt: input.tail.slice(-12000) } : null,
    waiting,
    unread: input.unread === true,
    relay: input.relay ? { active: input.relay.active, others: input.relay.others.filter(agent => agent !== input.relay!.active) } : null,
    plan: progress && progress.total > 0 ? { ...progress, items } : null
  }
}

export function orderMiniSessions(sessions: readonly MiniSession[]): MiniSession[] {
  const rank = (state: SessionState): number => state === 'needs' ? 0 : state === 'working' ? 1 : 2
  return [...sessions].sort((a, b) => rank(a.state) - rank(b.state))
}

/** A refused update is not marked sent, so the next tick publishes the newest trailing value. */
export function createMiniSnapshotGate(): { take(value: unknown, now: number): boolean } {
  let last = ''
  let at = -Infinity
  return { take(value, now) {
    if (now - at < 250) return false
    const next = JSON.stringify(value)
    if (next === last) return false
    last = next
    at = now
    return true
  } }
}

export const MINI_MIN_WIDTH = 300
export const MINI_MIN_HEIGHT = 52
export const MINI_FOLDED_HEIGHT = 58
export const MINI_WIDTH_SHARE = 0.3
export const MINI_HEIGHT_SHARE = 0.55
const MINI_WIDTH_CAP = 480
const MINI_HEIGHT_CAP = 640
const MINI_HEIGHT_FLOOR = 240
const MINI_DEFAULT_WIDTH = 360
const MINI_DEFAULT_HEIGHT = 480
const EDGE_GAP = 16

export interface MiniLimits { minWidth: number; minHeight: number; maxWidth: number; maxHeight: number }

/** What size the window may be on a work area: about 30% of its width and 55% of its height, never past the area. */
export function miniLimits(area: MiniBounds): MiniLimits {
  const maxWidth = Math.min(area.width, MINI_WIDTH_CAP, Math.max(MINI_MIN_WIDTH, Math.floor(area.width * MINI_WIDTH_SHARE)))
  const maxHeight = Math.min(area.height, MINI_HEIGHT_CAP, Math.max(MINI_HEIGHT_FLOOR, Math.floor(area.height * MINI_HEIGHT_SHARE)))
  return { minWidth: Math.min(MINI_MIN_WIDTH, maxWidth), minHeight: Math.min(MINI_MIN_HEIGHT, maxHeight), maxWidth, maxHeight }
}

const within = (value: number, low: number, high: number): number => Math.min(Math.max(value, low), high)

/** Place on a real work area, keeping the whole header reachable after monitor changes. A saved size from another monitor is clamped to this one. */
export function miniBounds(saved: MiniBounds | null, areas: readonly MiniBounds[], main: MiniBounds): MiniBounds {
  const area = saved && areas.find(a => saved.x < a.x + a.width && saved.x + saved.width > a.x && saved.y < a.y + a.height && saved.y + saved.height > a.y)
  const target = area || main
  const limits = miniLimits(target)
  const width = within(saved ? saved.width : MINI_DEFAULT_WIDTH, limits.minWidth, limits.maxWidth)
  const height = within(saved ? saved.height : MINI_DEFAULT_HEIGHT, limits.minHeight, limits.maxHeight)
  const x = area && saved ? within(saved.x, target.x, target.x + target.width - width) : target.x + target.width - width - EDGE_GAP
  const y = area && saved ? within(saved.y, target.y, target.y + target.height - height) : target.y + target.height - height - EDGE_GAP
  return { x: Math.max(target.x, x), y: Math.max(target.y, y), width, height }
}

/** Fits a window that is already open to a work area after the display changed under it (resolution, scaling, removal). */
export function miniClamp(current: MiniBounds, area: MiniBounds): MiniBounds {
  const limits = miniLimits(area)
  const width = within(current.width, limits.minWidth, limits.maxWidth)
  const height = within(current.height, limits.minHeight, limits.maxHeight)
  return {
    x: within(current.x, area.x, Math.max(area.x, area.x + area.width - width)),
    y: within(current.y, area.y, Math.max(area.y, area.y + area.height - height)),
    width, height
  }
}

/** Preserve the bottom anchor as content grows or folds, without moving off-screen test windows. Taller content scrolls inside the window. */
export function miniContentBounds(previous: MiniBounds, contentHeight: number, area: MiniBounds, offscreen = false): MiniBounds {
  const limits = miniLimits(area)
  const height = Math.min(limits.maxHeight, Math.max(limits.minHeight, Math.ceil(contentHeight)))
  const width = within(previous.width, limits.minWidth, limits.maxWidth)
  const y = offscreen ? previous.y : Math.max(area.y, Math.min(previous.y + previous.height - height, area.y + area.height - height - EDGE_GAP))
  return { ...previous, width, y, height }
}
