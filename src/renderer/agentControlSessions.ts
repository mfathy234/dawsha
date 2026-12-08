import { explainDetection } from '../shared/agentRules/engine'
import type { SessionListEntry } from '../shared/agentControlFormat'
import type { ReadState } from '../shared/agentControlFlows'
import { AGENT_NAMES } from '../shared/agents'
import { openedByLabel, type ScopePane } from '../shared/agentControlPanes'
import { sessionState } from '../shared/sessionState'
import { detectionOptions } from './agentDetection'
import { derivePanes, primaryTab, workFolderOfPane, type PaneView } from './derive'
import { titleOf } from './ptyActivity'
import { store } from './state'
import { getTerminal } from './terminals'

const SCREEN_ROWS = 30

export const viewById = (paneId: string): PaneView | undefined => derivePanes(store.state).find((view) => view.pane.id === paneId)

/** One of working, needs, done, idle, exited, or gone when the pane is no longer open. */
export function readState(view: PaneView | undefined): ReadState {
  if (!view) return 'gone'
  const base = sessionState({ status: view.status, attention: view.attention })
  if (base === 'exited' || base === 'needs') return base
  const tab = primaryTab(view.pane)
  const tail = getTerminal(tab.id)?.tailText(SCREEN_ROWS) ?? ''
  const detection = explainDetection(tab.agent, { text: tail, title: titleOf(tab.id) }, detectionOptions())
  if (detection?.state === 'blocked') return 'needs'
  return detection?.state === 'working' ? 'working' : base
}

export const readStateOf = (paneId: string): ReadState => readState(viewById(paneId))

/** "Claude (Platforms)": which agent, in which project. */
export const labelOf = (view: PaneView): string => openedByLabel(AGENT_NAMES[view.agent], view.project?.name ?? view.title)

export const scopeOf = (view: PaneView): ScopePane => ({ id: view.pane.id, isShell: view.agent === 'shell', projectId: view.project?.id ?? null, openedByPaneId: view.pane.openedBy?.paneId ?? null })

export function sessionEntries(callerPaneId: string): SessionListEntry[] {
  return derivePanes(store.state).filter((view) => view.agent !== 'shell').map((view) => {
    const by = view.pane.openedBy
    return {
      id: view.pane.id,
      name: view.title,
      agent: view.agent,
      state: readState(view),
      cwd: workFolderOfPane(store.state, view.pane) ?? '',
      openedBy: by ? { id: by.paneId, name: by.name, agent: by.agent } : null,
      ...(view.pane.id === callerPaneId ? { self: true } : {})
    }
  })
}

export function screenOf(view: PaneView, lines: number): string {
  return getTerminal(primaryTab(view.pane).id)?.tailText(lines) ?? ''
}
