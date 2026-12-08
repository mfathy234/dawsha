import { explainDetection } from '../shared/agentRules/engine'
import { promptRefusal, PromptStartWatch } from '../shared/promptGuard'
import { toast } from './components/toast'
import { derivePanes, matchAll } from './derive'
import { store } from './state'
import { getTerminal } from './terminals'
import { detectionOptions } from './agentDetection'
import { titleOf } from './ptyActivity'

const watch = new PromptStartWatch((message) => toast(message, 'info'), () => store.state.settings.agentStatus.promptStartNotice)
const submittedAt = new Map<string, number>()

function current(id: string) {
  const pane = store.state.panes.find((candidate) => candidate.tabs.some((tab) => tab.id === id))
  const tab = pane?.tabs.find((candidate) => candidate.id === id)
  if (!pane || !tab) return null
  const view = derivePanes(store.state).find((candidate) => candidate.pane.id === pane.id)
  const tail = getTerminal(id)?.tailText(30) ?? ''
  const detection = explainDetection(tab.agent, { text: tail, title: titleOf(id) }, detectionOptions())
  const state = store.state.waiting[pane.id] || store.state.attention[pane.id] === 'needs' ? 'needs' : detection?.state ?? view?.status
  const matches = matchAll(store.state)
  const transcript = matches.claude.get(id) ?? matches.codex.get(id)
  const freshTurn = view?.status === 'busy' && (transcript?.updatedAt ?? -Infinity) >= (submittedAt.get(id) ?? Infinity)
  const startState = detection?.state ?? (state === 'needs' ? 'needs' : freshTurn ? 'working' : 'idle')
  return { label: view?.title ?? tab.name ?? tab.titleHint ?? tab.label, agent: tab.agent, tail, state, status: tab.status, startState }
}

/** One gate for every desktop prompt source, including text inserted without Enter. */
export function sessionPromptRefusal(id: string): string | null {
  const session = current(id)
  if (!session) return 'That session is gone.'
  if (session.status === 'exited') return `${session.label} has exited.`
  return promptRefusal({ ...session, enabled: store.state.settings.agentStatus.guardApproval, detection: detectionOptions() })
}

/** The same gate, always on: an agent driving another agent never types into an approval, whatever the person's switch says. */
export function strictPromptRefusal(id: string): string | null {
  const session = current(id)
  if (!session) return 'That session is gone.'
  if (session.status === 'exited') return `${session.label} has exited.`
  return promptRefusal({ ...session, enabled: true, detection: detectionOptions() })
}

/** What the agent did since the last prompt was submitted: the signal that it took the prompt. */
export function promptStartState(id: string): 'working' | 'needs' | 'idle' | 'exited' | 'gone' {
  const session = current(id)
  if (!session) return 'gone'
  if (session.status === 'exited') return 'exited'
  if (session.startState === 'working') return 'working'
  return session.startState === 'needs' || session.startState === 'blocked' ? 'needs' : 'idle'
}

export function allowSessionPrompt(id: string): boolean {
  const refusal = sessionPromptRefusal(id)
  if (refusal) toast(refusal, 'info')
  return refusal === null
}

/** Call only once text was actually submitted, including a CLI's initial prompt argument. */
export function notePromptSubmitted(id: string): void {
  const session = current(id)
  if (!session || session.agent === 'shell') return
  submittedAt.set(id, Date.now())
  watch.submitted(id, session.label)
  observePromptStarts()
}

export function observePromptStarts(): void {
  for (const id of watch.ids()) {
    const session = current(id)
    watch.observe(id, session?.status === 'exited' ? 'exited' : session?.startState ?? 'gone')
  }
  const pending = new Set(watch.ids())
  for (const id of submittedAt.keys()) if (!pending.has(id)) submittedAt.delete(id)
}

store.subscribe(observePromptStarts)
