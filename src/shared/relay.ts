import { isAgent } from './agents'
import type { AgentKind, PaneWorktree } from './types'

export const RELAYS_MAX = 100
export const RELAY_LEGS_MAX = 400
export const RELAY_TITLE_MAX = 120
export const RELAY_SHORTCUT = 'Ctrl+Shift+M'

export type RelayJoinKind = 'start' | 'first' | 'return'

/** What an agent was given when it took over: the size of it and whether anything had to be cut. */
export interface RelayJoin {
  kind: RelayJoinKind
  /** Turns of the chat the agent was given (the whole chat on a first join, the missed ones on a return). */
  turns: number
  tokens: number
  trimmed: boolean
}

/** One stretch of the chat in which one agent was the active one. */
export interface RelayLeg {
  agent: AgentKind
  /** The agent's own CLI session; every stretch of the same agent shares it. */
  sessionId?: string
  at: number
  /** Turns of the chat before this stretch began. */
  fromTurn: number
  /** Turns of the chat when this stretch ended; absent while it is the active one. */
  toTurn?: number
  join: RelayJoin
}

export interface RelayRecord {
  id: string
  title: string
  projectId: string
  folder?: string
  worktree?: PaneWorktree
  activeAgent: AgentKind
  legs: RelayLeg[]
  fullAccess: boolean
  createdAt: number
  updatedAt: number
}

/** What a pane knows of its relay without a lookup: which relay it is and which agent is the active one. */
export interface RelayLink {
  id: string
  active: AgentKind
}

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)
const count = (value: unknown, max = 1_000_000): number => (typeof value === 'number' && Number.isFinite(value) ? Math.max(0, Math.min(max, Math.round(value))) : 0)

function sanitizeJoin(value: unknown): RelayJoin {
  const raw = isRecord(value) ? value : {}
  const kind: RelayJoinKind = raw.kind === 'first' || raw.kind === 'return' ? raw.kind : 'start'
  return { kind, turns: count(raw.turns), tokens: count(raw.tokens), trimmed: raw.trimmed === true }
}

function sanitizeLeg(value: unknown): RelayLeg | null {
  if (!isRecord(value) || !isAgent(value.agent)) return null
  const id = typeof value.sessionId === 'string' && /^[\w-]{1,128}$/.test(value.sessionId) ? value.sessionId : undefined
  const leg: RelayLeg = { agent: value.agent, at: count(value.at, 8.64e15), fromTurn: count(value.fromTurn), join: sanitizeJoin(value.join) }
  if (id) leg.sessionId = id
  if (typeof value.toTurn === 'number') leg.toTurn = count(value.toTurn)
  return leg
}

function sanitizeWorktree(value: unknown): PaneWorktree | undefined {
  if (!isRecord(value)) return undefined
  const { repo, path, branch } = value
  return typeof repo === 'string' && typeof path === 'string' && typeof branch === 'string' && repo && path && branch ? { repo, path, branch } : undefined
}

function sanitizeRelay(value: unknown): RelayRecord | null {
  if (!isRecord(value)) return null
  const id = typeof value.id === 'string' && /^[\w-]{1,64}$/.test(value.id) ? value.id : null
  const projectId = typeof value.projectId === 'string' && value.projectId !== '' ? value.projectId : null
  const legs = (Array.isArray(value.legs) ? value.legs : []).map(sanitizeLeg).filter((leg): leg is RelayLeg => leg !== null).slice(-RELAY_LEGS_MAX)
  if (!id || !projectId || legs.length === 0) return null
  const active = isAgent(value.activeAgent) && legs.some((leg) => leg.agent === value.activeAgent) ? value.activeAgent : legs[legs.length - 1].agent
  const record: RelayRecord = {
    id,
    title: typeof value.title === 'string' ? value.title.slice(0, RELAY_TITLE_MAX) : '',
    projectId,
    activeAgent: active,
    legs,
    fullAccess: value.fullAccess === true,
    createdAt: count(value.createdAt, 8.64e15),
    updatedAt: count(value.updatedAt, 8.64e15)
  }
  if (typeof value.folder === 'string' && value.folder !== '') record.folder = value.folder
  const worktree = sanitizeWorktree(value.worktree)
  if (worktree) record.worktree = worktree
  return record
}

/** The saved relays, newest changes last; unknown shapes and relays of projects that are gone are dropped. */
export function sanitizeRelays(value: unknown, projectIds?: ReadonlySet<string>): RelayRecord[] {
  const seen = new Set<string>()
  const out: RelayRecord[] = []
  for (const item of Array.isArray(value) ? value : []) {
    const record = sanitizeRelay(item)
    if (!record || seen.has(record.id) || (projectIds && !projectIds.has(record.projectId))) continue
    seen.add(record.id)
    out.push(record)
  }
  return out.slice(-RELAYS_MAX)
}

export function newRelay(input: { id: string; title: string; projectId: string; agent: AgentKind; fullAccess: boolean; now: number; folder?: string; worktree?: PaneWorktree }): RelayRecord {
  const record: RelayRecord = {
    id: input.id,
    title: input.title.slice(0, RELAY_TITLE_MAX),
    projectId: input.projectId,
    activeAgent: input.agent,
    legs: [{ agent: input.agent, at: input.now, fromTurn: 0, join: { kind: 'start', turns: 0, tokens: 0, trimmed: false } }],
    fullAccess: input.fullAccess,
    createdAt: input.now,
    updatedAt: input.now
  }
  if (input.folder) record.folder = input.folder
  if (input.worktree) record.worktree = input.worktree
  return record
}

/** The agents that have joined, in the order they first did. */
export function joinedAgents(relay: Pick<RelayRecord, 'legs'>): AgentKind[] {
  const seen: AgentKind[] = []
  for (const leg of relay.legs) if (!seen.includes(leg.agent)) seen.push(leg.agent)
  return seen
}

export const hasJoined = (relay: Pick<RelayRecord, 'legs'>, agent: AgentKind): boolean => relay.legs.some((leg) => leg.agent === agent)

export function sessionOf(relay: Pick<RelayRecord, 'legs'>, agent: AgentKind): string | undefined {
  for (let index = relay.legs.length - 1; index >= 0; index -= 1) if (relay.legs[index].agent === agent && relay.legs[index].sessionId) return relay.legs[index].sessionId
  return undefined
}

/** Records the CLI session an agent runs in on every stretch of that agent. The same object comes back when nothing changed. */
export function withSession(relay: RelayRecord, agent: AgentKind, sessionId: string): RelayRecord {
  if (!relay.legs.some((leg) => leg.agent === agent && leg.sessionId !== sessionId)) return relay
  return { ...relay, legs: relay.legs.map((leg) => (leg.agent === agent ? { ...leg, sessionId } : leg)) }
}

/** Ends the active stretch at `turns` and starts one for `agent`. */
export function withSwitch(relay: RelayRecord, agent: AgentKind, join: RelayJoin, turns: number, now: number): RelayRecord {
  const closed = relay.legs.map((leg, index) => (index === relay.legs.length - 1 && leg.toTurn === undefined ? { ...leg, toTurn: turns } : leg))
  const leg: RelayLeg = { agent, at: now, fromTurn: turns, join }
  const known = sessionOf(relay, agent)
  if (known) leg.sessionId = known
  return { ...relay, activeAgent: agent, legs: [...closed, leg].slice(-RELAY_LEGS_MAX), updatedAt: now }
}

/** Where the turns an agent has not seen begin: the turn count at the end of its last stretch. */
export function lastSeenTurn(relay: Pick<RelayRecord, 'legs'>, agent: AgentKind): number {
  for (let index = relay.legs.length - 1; index >= 0; index -= 1) {
    const leg = relay.legs[index]
    if (leg.agent === agent) return leg.toTurn ?? leg.fromTurn
  }
  return 0
}

export const activeLeg = (relay: Pick<RelayRecord, 'legs'>): RelayLeg => relay.legs[relay.legs.length - 1]

export function relayTitle(prompt: string, limit = 60): string {
  const line = prompt.replace(/\s+/g, ' ').trim()
  return line.length > limit ? `${line.slice(0, limit - 3)}...` : line
}
