import { joinedAgents } from '../../shared/relay'
import type { TabAgent } from '../../shared/types'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { relayRecord } from '../relayActions'
import type { PaneState } from '../state'
import { agentMark } from './agentMark'
import './relay.css'

/** The agents that have joined a relay pane, in the order they did; empty for any other pane. */
export const relayAgents = (pane: PaneState): TabAgent[] => {
  const record = pane.relay ? relayRecord(pane.relay.id) : undefined
  return record ? joinedAgents(record) : []
}

/** A string that changes when a relay pane's marks would, so a list can tell it must draw them again. */
export const relayKey = (pane: PaneState): string => (pane.relay ? `${pane.relay.active}:${relayAgents(pane).join('')}` : '')

/** The relay icon with a small mark for each agent that joined. */
export function relayMarks(pane: PaneState): HTMLElement {
  return h(
    'span',
    { class: 'relay-marks', title: `Relay chat: ${relayAgents(pane).join(', ')}`, role: 'img', 'aria-label': 'Relay chat' },
    icon(ICONS.relay),
    ...relayAgents(pane).map((agent) => agentMark(agent, 'small'))
  )
}

/** What a session row, tab or header shows in front of its name: the agent's mark, or for a relay chat the relay icon and every joined agent. */
export function sessionMark(pane: PaneState, agent: TabAgent): HTMLElement | null {
  return pane.relay ? relayMarks(pane) : agentMark(agent)
}
