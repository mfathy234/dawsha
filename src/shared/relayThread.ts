import type { ChatItem } from './chatLog'
import type { RelayLeg, RelayRecord } from './relay'
import { isRelayPrompt, switchNote } from './relayText'
import type { AgentKind } from './types'

export type AgentLogs = Partial<Record<AgentKind, readonly ChatItem[]>>

export interface MergedThread {
  items: ChatItem[]
  /** For each agent whose own log ends in a usage limit: when it resets (null when it did not say). */
  limited: Partial<Record<AgentKind, number | null>>
}

export interface LogPart {
  items: ChatItem[]
  /** The text Dawsha handed the agent that opens this part; the first part has none. */
  prompt?: string
}

/** An agent's log cut at the texts Dawsha handed it: part 0 is what came before the first, part N what followed the Nth. */
export function splitAtRelayPrompts(items: readonly ChatItem[]): LogPart[] {
  const parts: LogPart[] = [{ items: [] }]
  for (const item of items) {
    if (item.kind === 'message' && item.role === 'user' && isRelayPrompt(item.text)) parts.push({ items: [], prompt: item.text })
    else parts[parts.length - 1].items.push(item)
  }
  return parts
}

function tag(item: ChatItem, agent: AgentKind): ChatItem {
  return item.kind === 'notice' ? item : { ...item, agent }
}

/** The parts of one agent's log that belong to each of its stretches in the chat. A stretch with nothing logged yet gets an empty part. */
function stretchesOf(legs: readonly RelayLeg[], agent: AgentKind, log: readonly ChatItem[]): LogPart[] {
  const own = legs.filter((leg) => leg.agent === agent)
  const parts = splitAtRelayPrompts(log)
  const startsWithPrompt = own[0]?.join.kind !== 'start'
  const expected = own.filter((leg) => leg.join.kind !== 'start').length
  const shift = Math.max(0, expected - (parts.length - 1))
  return own.map((_, index) => {
    const at = index + (startsWithPrompt ? 1 : 0) - shift
    return at >= 0 ? (parts[at] ?? { items: [] }) : { items: [] }
  })
}

/**
 * One thread out of every agent's own log: each stretch's turns in order, each marked with its agent, and a divider
 * wherever the active agent changed. The texts Dawsha handed the agents are not turns of the user, so they do not show.
 */
export function mergeRelayThread(relay: Pick<RelayRecord, 'legs'>, logs: AgentLogs): MergedThread {
  const items: ChatItem[] = []
  const limited: MergedThread['limited'] = {}
  const taken = new Map<AgentKind, number>()
  relay.legs.forEach((leg, index) => {
    const log = logs[leg.agent] ?? []
    const stretch = taken.get(leg.agent) ?? 0
    taken.set(leg.agent, stretch + 1)
    const part = stretchesOf(relay.legs, leg.agent, log)[stretch] ?? { items: [] }
    if (index > 0) {
      items.push({ kind: 'notice', id: `relay-switch-${index}`, notice: 'switch', text: switchNote(leg.agent, leg.join), at: leg.at, switched: { agent: leg.agent, join: leg.join }, ...(part.prompt ? { detail: part.prompt } : {}) })
    }
    const tagged = part.items.map((item) => tag(item, leg.agent))
    items.push(...tagged)
    const last = tagged[tagged.length - 1]
    if (last?.kind === 'notice' && last.notice === 'limit') limited[leg.agent] = last.resetsAt ?? null
    else if (last) delete limited[leg.agent]
  })
  return { items, limited }
}

/** What the thread holds after its first `seenTurns` turns: the part an agent that left then has not seen. */
export const itemsAfterTurn = (items: readonly ChatItem[], seenTurns: number): ChatItem[] => {
  let turn = 0
  const out: ChatItem[] = []
  for (const item of items) {
    if (item.kind === 'message' && item.role === 'user') turn += 1
    if (item.kind === 'notice' && item.notice === 'switch') continue
    if (turn > seenTurns) out.push(item)
  }
  return out
}
