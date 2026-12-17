import { AGENTS, AGENT_NAMES } from './agents'
import { clockTime } from './chatLimit'
import type { RelayRecord } from './relay'
import { hasJoined, lastSeenTurn } from './relay'
import { switchHint } from './relayText'
import type { AgentKind } from './types'

export interface AgentAvailability {
  /** Installed (and so startable). Unknown counts as installed: the check may not have returned yet. */
  installed: (agent: AgentKind) => boolean
  /** Agents whose own log ends in a usage limit, with when it resets. */
  limited: Partial<Record<AgentKind, number | null>>
  now: number
}

export type ChoiceState = 'active' | 'ready' | 'limited' | 'missing'

export interface AgentChoice {
  agent: AgentKind
  name: string
  state: ChoiceState
  /** The line beside the name. */
  hint: string
  /** When a limited agent is back, if it said. */
  resetsAt: number | null
}

function stateOf(agent: AgentKind, availability: AgentAvailability): { state: ChoiceState; resetsAt: number | null } {
  if (!availability.installed(agent)) return { state: 'missing', resetsAt: null }
  const limit = availability.limited[agent]
  if (limit === undefined) return { state: 'ready', resetsAt: null }
  if (limit !== null && limit <= availability.now) return { state: 'ready', resetsAt: null }
  return { state: 'limited', resetsAt: limit }
}

export const limitedHint = (resetsAt: number | null): string => (resetsAt === null ? 'limit reached' : `limit reached, back ${clockTime(resetsAt)}`)

export interface MenuInput {
  relay: Pick<RelayRecord, 'legs' | 'activeAgent'>
  /** Turns the chat has now. */
  turns: number
  /** What a first join would read, in tokens. */
  joinTokens: number
  availability: AgentAvailability
}

/** Every agent Dawsha knows, as the switch menu lists it: what switching to it would do, or why it cannot be picked. */
export function switchChoices(input: MenuInput): AgentChoice[] {
  return AGENTS.map((agent) => {
    const { state, resetsAt } = stateOf(agent, input.availability)
    const name = AGENT_NAMES[agent]
    if (agent === input.relay.activeAgent) return { agent, name, state: 'active', hint: 'active', resetsAt: null }
    if (state === 'missing') return { agent, name, state, hint: 'not installed', resetsAt }
    if (state === 'limited') return { agent, name, state, hint: limitedHint(resetsAt), resetsAt }
    const missed = Math.max(0, input.turns - lastSeenTurn(input.relay, agent))
    return { agent, name, state, hint: switchHint(hasJoined(input.relay, agent), false, input.joinTokens, missed).text, resetsAt }
  })
}

/** The other agents a limit card offers: every one that is installed, with those still at their own limit marked. */
export function limitChoices(current: AgentKind, availability: AgentAvailability): AgentChoice[] {
  return AGENTS.filter((agent) => agent !== current).flatMap((agent): AgentChoice[] => {
    const { state, resetsAt } = stateOf(agent, availability)
    if (state === 'missing') return []
    return [{ agent, name: AGENT_NAMES[agent], state, hint: state === 'limited' ? limitedHint(resetsAt) : '', resetsAt }]
  })
}
