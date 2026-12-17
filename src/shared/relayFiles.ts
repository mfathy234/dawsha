import { isAgent } from './agents'
import type { AgentKind } from './types'

export const RELAY_FILE_KEEP = 30
export const RELAY_FILE_MAX_BYTES = 2_000_000
const RELAY_ID = /^[\w-]{1,64}$/

export interface RelayTextRequest {
  relayId: string
  agent: AgentKind
  kind: 'first' | 'return'
  text: string
}

export type RelayTextResult = { status: 'saved'; path: string } | { status: 'error'; message: string }

/** Checks what crossed the IPC boundary. */
export function parseRelayTextRequest(value: unknown): RelayTextRequest | null {
  if (typeof value !== 'object' || value === null) return null
  const { relayId, agent, kind, text } = value as Record<string, unknown>
  if (typeof relayId !== 'string' || !RELAY_ID.test(relayId)) return null
  if (!isAgent(agent) || (kind !== 'first' && kind !== 'return')) return null
  if (typeof text !== 'string' || text.trim() === '') return null
  return { relayId, agent, kind, text }
}

const two = (value: number): string => String(value).padStart(2, '0')

export function relayFileName(agent: AgentKind, kind: 'first' | 'return', now: Date): string {
  const day = `${now.getFullYear()}${two(now.getMonth() + 1)}${two(now.getDate())}`
  const time = `${two(now.getHours())}${two(now.getMinutes())}${two(now.getSeconds())}${String(now.getMilliseconds()).padStart(3, '0')}`
  return `${agent}-${kind}-${day}-${time}.md`
}

/** Names to delete so that only the newest `keep` files stay. */
export function staleRelayFiles(files: readonly { name: string; modifiedAt: number }[], keep: number = RELAY_FILE_KEEP): string[] {
  return files
    .filter((file) => file.name.endsWith('.md'))
    .sort((a, b) => b.modifiedAt - a.modifiedAt || b.name.localeCompare(a.name))
    .slice(keep)
    .map((file) => file.name)
}
