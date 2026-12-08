import { ApprovalBroker, requestTitle, type ApprovalDecision, type ApprovalInput } from '../shared/agentApprovals'
import { focusPane } from './actions'
import { recordNotification } from './notificationHistory'
import { store } from './state'

const broker = new ApprovalBroker((pending) => store.patch({ agentRequests: pending }))

/** Waits for the person's answer to what an agent asked to do. */
export function askApproval(input: ApprovalInput): Promise<ApprovalDecision> {
  const answer = broker.ask(input)
  const waiting = (): boolean => store.state.agentRequests.some((request) => request.callerPaneId === input.callerPaneId)
  if (waiting()) recordNotification(requestTitle(input), 'needs', { label: 'Show', run: () => focusPane(input.callerPaneId), valid: waiting })
  return answer
}

export const answerRequest = (id: number, decision: 'once' | 'always' | 'deny'): void => {
  broker.decide(id, decision)
}

/** Denies requests of panes that closed, and forgets every Always when agent control goes off. */
export function watchAgentRequests(): void {
  let on = store.state.settings.agentStatus.agentControl
  store.subscribe(() => {
    const now = store.state.settings.agentStatus.agentControl
    if (on && !now) broker.reset()
    on = now
    for (const request of store.state.agentRequests) {
      const gone = (id: string | null): boolean => id !== null && !store.state.panes.some((pane) => pane.id === id)
      if (gone(request.callerPaneId) || gone(request.targetPaneId)) broker.cancelFor(gone(request.callerPaneId) ? request.callerPaneId : (request.targetPaneId as string))
    }
  })
}
