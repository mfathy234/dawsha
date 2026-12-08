import { errorEnvelope, okEnvelope, type AgentAction, type Envelope } from '../shared/agentControl'
import { canReadWithoutAsking, projectForFolder } from '../shared/agentControlPanes'
import { openLimit } from '../shared/agentControlRate'
import { runPromptFlow, waitForState, waitUntilReady, type Clock } from '../shared/agentControlFlows'
import type { ApprovalDecision, ApprovalInput } from '../shared/agentApprovals'
import { AGENT_NAMES } from '../shared/agents'
import { folderName, type AgentCaller, type CliReply } from '../shared/cli'
import { normalizePath } from '../shared/sessionMatch'
import { chatSendTo } from './agentControlSend'
import { askApproval } from './agentApprovals'
import { openAgentPane } from './agentControlStart'
import { labelOf, readState, readStateOf, scopeOf, screenOf, sessionEntries, viewById } from './agentControlSessions'
import { closeAndOffer, focusPane, closePane } from './actions'
import { toast } from './components/toast'
import { derivePanes, primaryTab } from './derive'
import { recordNotification } from './notificationHistory'
import { promptStartState, strictPromptRefusal } from './promptGuard'
import { store } from './state'
import { getTerminal } from './terminals'

const clock: Clock = { now: () => Date.now(), sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)) }

const note = (message: string): void => void recordNotification(message, 'info')

function refusedBy(decision: ApprovalDecision): Envelope | null {
  if (decision === 'deny') return errorEnvelope('approval_denied', 'The person said no. Do not retry the same action.')
  if (decision === 'timeout') return errorEnvelope('approval_timeout', 'The person did not answer in 2 minutes.')
  return null
}

async function ask(input: ApprovalInput, wanted: boolean): Promise<Envelope | null> {
  if (!wanted) return null
  return refusedBy(await askApproval(input))
}

async function startAction(caller: AgentCaller, action: Extract<AgentAction, { kind: 'start' }>): Promise<Envelope> {
  const from = viewById(caller.paneId)
  if (!from) return errorEnvelope('not_found', 'Your own pane is no longer open.')
  const folder = action.cwd ?? caller.cwd
  const project = projectForFolder(store.state.settings.projects, folder, normalizePath) ?? from.project
  if (!project) return errorEnvelope('invalid_cwd', 'No Dawsha project holds that folder.')
  const limit = openLimit(derivePanes(store.state).map(scopeOf), caller.paneId)
  if (limit) return errorEnvelope(limit.code, limit.message)
  const callerLabel = labelOf(from)
  const refused = await ask({ kind: 'open', callerPaneId: caller.paneId, callerLabel, callerAgent: caller.agent, targetPaneId: null, targetLabel: `a new ${AGENT_NAMES[action.agent]} pane`, targetAgent: action.agent, cwd: folder, text: action.prompt }, store.state.settings.agentStatus.agentControlAskOpen)
  if (refused) {
    note(`${callerLabel}: opening a ${AGENT_NAMES[action.agent]} pane was not allowed`)
    return refused
  }
  const opened = openAgentPane({ projectId: project.id, agent: action.agent, folder, name: action.name, prompt: action.prompt, focus: action.focus, besidePaneId: caller.paneId, openedBy: { paneId: caller.paneId, agent: caller.agent, name: callerLabel } })
  if (!opened) return errorEnvelope('not_found', 'The project is gone.')
  announceOpened(callerLabel, action, folder, opened.paneId)
  const ready = await waitUntilReady(opened.paneId, () => {
    const view = viewById(opened.paneId)
    const tab = view ? primaryTab(view.pane) : null
    return { state: readState(view), tail: tab ? (getTerminal(tab.id)?.tailText(30) ?? '') : '', running: tab?.status === 'running' }
  }, { hasPrompt: action.prompt !== undefined }, clock)
  return ready.ok ? okEnvelope({ id: opened.paneId, agent: action.agent, cwd: folder, state: readStateOf(opened.paneId) }) : ready
}

function announceOpened(callerLabel: string, action: Extract<AgentAction, { kind: 'start' }>, folder: string, paneId: string): void {
  const view = viewById(paneId)
  const detail = `${view?.title ?? AGENT_NAMES[action.agent]}, in ${folderName(folder)}`
  toast(`${callerLabel} opened a ${AGENT_NAMES[action.agent]} pane\n${detail}`, 'info', {
    label: 'Show',
    run: () => focusPane(paneId),
    secondary: { label: 'Close pane', run: () => void closePane(paneId) }
  })
}

async function promptAction(caller: AgentCaller, action: Extract<AgentAction, { kind: 'prompt' }>): Promise<Envelope> {
  const from = viewById(caller.paneId)
  const target = viewById(action.id)
  if (!from) return errorEnvelope('not_found', 'Your own pane is no longer open.')
  if (!target) return errorEnvelope('not_found', `No session ${action.id}. Run dawsha agent list.`)
  const tab = primaryTab(target.pane)
  if (target.pane.id === caller.paneId) return errorEnvelope('bad_args', 'A session cannot send a prompt to itself.')
  if (tab.agent === 'shell') return errorEnvelope('bad_args', 'Prompts only go to agent sessions, not shells.')
  const callerLabel = labelOf(from)
  const targetLabel = labelOf(target)
  const refused = await ask({ kind: 'prompt', callerPaneId: caller.paneId, callerLabel, callerAgent: caller.agent, targetPaneId: target.pane.id, targetLabel, targetAgent: tab.agent, text: action.text }, store.state.settings.agentStatus.agentControlAskPrompt)
  if (refused) {
    note(`${callerLabel}: a prompt to ${targetLabel} was not allowed`)
    return refused
  }
  note(`${callerLabel} sent a prompt to ${targetLabel}`)
  return runPromptFlow({
    refusal: () => strictPromptRefusal(tab.id),
    send: () => chatSendTo(tab.id, tab.agent, action.text),
    started: () => promptStartState(tab.id),
    read: () => readStateOf(target.pane.id)
  }, { wait: action.wait, timeoutMs: action.timeoutMs }, clock)
}

async function closeAction(caller: AgentCaller, id: string): Promise<Envelope> {
  const view = viewById(id)
  if (!view) return errorEnvelope('not_found', `No session ${id}. Run dawsha agent list.`)
  if (view.pane.openedBy?.paneId !== caller.paneId) return errorEnvelope('not_opened_by_you', 'You can only close panes you opened yourself with dawsha agent start.')
  note(`${labelOf(viewById(caller.paneId) ?? view)} closed the pane it opened: ${view.title}`)
  await closeAndOffer(view.pane.id, view.title)
  return okEnvelope({ id })
}

async function readAction(caller: AgentCaller, id: string, lines: number): Promise<Envelope> {
  const from = viewById(caller.paneId)
  const view = viewById(id)
  if (!from) return errorEnvelope('not_found', 'Your own pane is no longer open.')
  if (!view || view.agent === 'shell') return errorEnvelope('not_found', `No session ${id}. Run dawsha agent list.`)
  if (view.pane.id !== from.pane.id && !canReadWithoutAsking(scopeOf(from), scopeOf(view))) {
    const callerLabel = labelOf(from)
    const targetLabel = labelOf(view)
    const refused = await ask({ kind: 'read', callerPaneId: caller.paneId, callerLabel, callerAgent: caller.agent, targetPaneId: view.pane.id, targetLabel, targetAgent: view.agent }, true)
    if (refused) {
      note(`${callerLabel}: reading ${targetLabel} was not allowed`)
      return refused
    }
    note(`${callerLabel} read the screen of ${targetLabel}`)
  }
  return okEnvelope({ id, state: readState(view), text: screenOf(view, lines) })
}

function waitAction(action: Extract<AgentAction, { kind: 'wait' }>): Promise<Envelope> {
  if (viewById(action.id)?.agent === 'shell') return Promise.resolve(errorEnvelope('not_found', `No session ${action.id}. Run dawsha agent list.`))
  return waitForState(() => readStateOf(action.id), action.until, action.timeoutMs, clock)
}

async function execute(caller: AgentCaller, action: AgentAction): Promise<Envelope> {
  switch (action.kind) {
    case 'list': return okEnvelope(sessionEntries(caller.paneId))
    case 'start': return startAction(caller, action)
    case 'prompt': return promptAction(caller, action)
    case 'wait': return waitAction(action)
    case 'read': return readAction(caller, action.id, action.lines)
    case 'close': return closeAction(caller, action.id)
    case 'skill': return errorEnvelope('bad_args', 'The skill is answered by Dawsha itself.')
  }
}

/** Runs one `dawsha agent` command for a caller main has already authenticated. The reply is a JSON envelope. */
export async function runAgentControl(caller: AgentCaller, action: AgentAction): Promise<CliReply> {
  let envelope: Envelope
  try {
    envelope = await execute(caller, action)
  } catch (error) {
    envelope = errorEnvelope('dawsha_unavailable', (error as Error).message)
  }
  return { ok: envelope.ok, exit: envelope.ok ? 0 : 1, out: JSON.stringify(envelope) }
}
