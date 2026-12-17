import { AGENTS, AGENT_NAMES } from '../shared/agents'
import { startPresetSession } from './actions'
import { openContextMenu, type ContextEntry } from './components/contextMenu'
import { toast } from './components/toast'
import { derivePanes, type PaneView } from './derive'
import { insertIntoSession } from './files/filesActions'
import { waitForSessionOutput, waitUntil } from './files/sessionWait'
import { lastOutputAt } from './ptyActivity'
import { store } from './state'
import { paneTerminal } from './terminalActions'

const SESSION_START_WAIT_MS = 15_000
const SESSION_SETTLE_MS = 3000
const SESSION_QUIET_MS = 600

const wait = (ms: number): Promise<void> => new Promise((resolve) => window.setTimeout(resolve, ms))
const same = (a: string, b: string): boolean => a.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase() === b.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase()

export interface AgentSend {
  /** The prompt to add to the session. It is typed, never submitted. */
  text: string
  /** The folder the text is about; sessions of that project come first. */
  folder?: string | null
  anchor: HTMLElement
  label?: string
}

const folderOf = (view: PaneView): string | null => view.pane.folder ?? view.project?.folder ?? null

/** Open sessions an agent can answer in: the project's own when the folder is known, otherwise every live one. */
export function liveAgentSessions(folder?: string | null): PaneView[] {
  const live = derivePanes(store.state).filter((view) => view.agent !== 'shell' && !view.activeExited && paneTerminal(view.pane.id) !== undefined)
  if (!folder) return live
  const own = live.filter((view) => { const at = folderOf(view); return at !== null && (same(at, folder) || same(view.project?.folder ?? '', folder)) })
  return own.length > 0 ? own : live
}

function projectFor(folder?: string | null): string | null {
  const state = store.state
  const byFolder = folder ? state.settings.projects.find((project) => same(project.folder, folder)) : undefined
  if (byFolder) return byFolder.id
  const focused = state.panes.find((pane) => pane.id === state.focusedId)
  return focused?.projectId ?? state.settings.projects[0]?.id ?? null
}

function deliver(paneId: string, title: string, text: string): void {
  if (insertIntoSession(paneId, text)) toast(`Added to ${title}. Press Enter there to send it.`, 'info')
}

async function startAndDeliver(agent: (typeof AGENTS)[number], folder: string | null | undefined, text: string): Promise<void> {
  const projectId = projectFor(folder)
  if (!projectId) return toast('Add a project first, then start a session in it.', 'info')
  toast(`Starting a ${AGENT_NAMES[agent]} session…`, 'info')
  const paneId = await startPresetSession({ projectId, agent, prompt: '' })
  if (!paneId) return toast('The session could not be started.')
  const tabId = (): string | undefined => store.state.panes.find((pane) => pane.id === paneId)?.activeTabId
  const options = { timeoutMs: SESSION_START_WAIT_MS, stepMs: 200, sleep: wait }
  await waitUntil(() => paneTerminal(paneId) !== undefined, options)
  await waitForSessionOutput(() => lastOutputAt(tabId() ?? ''), Date.now, options, SESSION_QUIET_MS, SESSION_SETTLE_MS)
  const title = derivePanes(store.state).find((view) => view.pane.id === paneId)?.title ?? `${AGENT_NAMES[agent]} session`
  deliver(paneId, title, text)
}

/** Sends text to the session's agent: straight in when one session is open, a menu to pick when several are, or a menu of new sessions when none is. */
export function sendToAgent(send: AgentSend): void {
  const sessions = liveAgentSessions(send.folder)
  if (sessions.length === 1) return deliver(sessions[0].pane.id, sessions[0].title, send.text)
  const entries: ContextEntry[] = sessions.length > 0
    ? [{ heading: 'Send to session' }, ...sessions.map((view): ContextEntry => ({ label: view.title, run: () => deliver(view.pane.id, view.title, send.text) })), 'separator']
    : [{ heading: 'No session is open' }]
  entries.push(...AGENTS.map((agent): ContextEntry => ({ label: `New ${AGENT_NAMES[agent]} session`, run: () => void startAndDeliver(agent, send.folder, send.text) })))
  const box = send.anchor.getBoundingClientRect()
  openContextMenu({ x: box.left, y: box.bottom + 2, anchor: box, label: send.label ?? 'Send to agent', entries, returnFocus: send.anchor })
}
