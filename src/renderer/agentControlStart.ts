import { insertBeside } from '../shared/agentControlPanes'
import { AGENT_NAMES } from '../shared/agents'
import { DEFAULT_FONT_SIZE, clampFontSize, type AgentKind } from '../shared/types'
import { largeOf, launch, makeTerm, persistWorkspace, refreshBranches, refreshGitChanges } from './actions'
import { newId, projectById, store, type PaneState, type TermState } from './state'

export interface AgentPaneRequest {
  projectId: string
  agent: AgentKind
  folder: string
  name?: string
  prompt?: string
  focus: boolean
  besidePaneId: string
  openedBy: NonNullable<PaneState['openedBy']>
}

/** Opens a pane right after the caller's, marked as opened by that agent. The agent starts at once; the caller waits for it separately. */
export function openAgentPane(request: AgentPaneRequest): { paneId: string; termId: string } | null {
  const project = projectById(store.state, request.projectId)
  if (!project) return null
  const tab: TermState = {
    ...makeTerm(request.agent, []),
    titleHint: request.name ?? `${AGENT_NAMES[request.agent]} for ${request.openedBy.name}`,
    ...(request.name ? { name: request.name } : {}),
    ...(request.prompt ? { prompt: request.prompt } : {})
  }
  const pane: PaneState = {
    id: newId(),
    projectId: project.id,
    tabs: [tab],
    activeTabId: tab.id,
    folder: request.folder,
    openedBy: request.openedBy,
    fontSize: clampFontSize(project.fontSize ?? DEFAULT_FONT_SIZE)
  }
  store.set((s) => {
    const panes = insertBeside(s.panes, request.besidePaneId, pane)
    const base = { ...s, largePaneId: largeOf(s), panes, quickPickOpen: false }
    return request.focus ? { ...base, focusedId: pane.id, maximizedId: s.maximizedId ? pane.id : null, view: 'grid', sidebarOverride: null } : base
  })
  persistWorkspace()
  void refreshBranches()
  void refreshGitChanges()
  void launch(pane.id, tab.id, false)
  return { paneId: pane.id, termId: tab.id }
}
