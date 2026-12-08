import type { AgentActionKind, Envelope } from './agentControl'
import { table } from './cli'

export interface SessionListEntry {
  id: string
  name: string
  agent: string
  state: string
  cwd: string
  openedBy: { id: string; name: string; agent: string } | null
  self?: boolean
}

const str = (value: unknown): string => (typeof value === 'string' ? value : '')

function humanList(result: unknown): string {
  const sessions = Array.isArray(result) ? (result as SessionListEntry[]) : []
  if (sessions.length === 0) return 'No sessions.'
  return table(
    ['ID', 'NAME', 'AGENT', 'STATE', 'OPENED BY', 'CWD'],
    sessions.map((s) => [s.self ? `${s.id} (you)` : s.id, s.name, s.agent, s.state, s.openedBy ? `${s.openedBy.agent} ${s.openedBy.id}` : '-', s.cwd])
  )
}

/** The reply a person reads in a terminal. Scripts and agents get the JSON instead. */
export function humanReply(kind: AgentActionKind | null, envelope: Envelope): string {
  if (!envelope.ok) return `error ${envelope.error.code}: ${envelope.error.message}`
  const result = envelope.result as Record<string, unknown> | unknown[] | string
  if (kind === 'list') return humanList(result)
  if (kind === 'skill') return str(result)
  if (kind === 'read') return str((result as Record<string, unknown>).text)
  if (kind === 'start') return `Started pane ${str((result as Record<string, unknown>).id)}`
  if (kind === 'close') return `Closed pane ${str((result as Record<string, unknown>).id)}`
  const state = str((result as Record<string, unknown>).state)
  return kind === 'prompt' ? `Sent. State: ${state}` : `State: ${state}`
}

export const renderReply = (kind: AgentActionKind | null, envelope: Envelope, tty: boolean): string =>
  tty ? humanReply(kind, envelope) : JSON.stringify(envelope)
