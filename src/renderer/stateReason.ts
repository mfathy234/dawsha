import { explainDetection } from '../shared/agentRules/engine'
import { describeState, type StateNote } from '../shared/agentRules/explainFormat'
import type { SessionState } from '../shared/sessionState'
import { detectionOptions } from './agentDetection'
import type { PaneView } from './derive'
import { titleOf } from './ptyActivity'
import { stateSince } from './stateClock'
import { getTerminal } from './terminals'

const SCREEN_ROWS = 24

/** What the engine sees for this pane right now, phrased for the reason popover. */
export function stateNoteFor(view: PaneView, state: SessionState): StateNote {
  const screen = getTerminal(view.primaryTabId)?.tailText(SCREEN_ROWS) ?? ''
  const title = titleOf(view.primaryTabId)
  const detection = explainDetection(view.agent, { title, text: screen }, detectionOptions())
  return describeState({ state, agent: view.agent, detection, screen, title, since: stateSince(view.pane.id, state, view.now), now: view.now })
}
