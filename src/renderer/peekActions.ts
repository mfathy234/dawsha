import { parsePermissionDetail } from '../shared/permissionPrompt'
import { peekRequest, quickAnswers, type PeekOrigin, type QuickAnswer } from '../shared/peek'
import { answerPermission, focusPane, focusPaneFromNotification, permissionTail } from './actions'
import { toast } from './components/toast'
import { derivePanes } from './derive'
import { paneById, store } from './state'
import { getTerminal } from './terminals'

/** Opens the peek when the setting is on; otherwise falls back to the old behaviour of switching to the pane. */
export function peekSession(paneId: string, origin: PeekOrigin): boolean {
  if (!paneById(store.state, paneId)) return false
  const shown = origin !== 'notification' && store.state.view === 'grid' && store.state.focusedId === paneId
  const request = shown ? null : peekRequest(paneId, origin, store.state.settings.agentStatus.peekAgents)
  if (!request) {
    if (origin === 'notification') focusPaneFromNotification(paneId)
    else focusPane(paneId)
    return false
  }
  store.patch({ peek: request })
  return true
}

export function closeAgentPeek(): void {
  if (store.state.peek !== null) store.patch({ peek: null })
}

export function keepPeekAsPane(): void {
  const peek = store.state.peek
  if (!peek) return
  closeAgentPeek()
  focusPane(peek.paneId)
}

export function peekAnswersFor(paneId: string): QuickAnswer[] {
  const tail = permissionTail(paneId)
  return tail === '' ? [] : quickAnswers(parsePermissionDetail(tail))
}

/** Quick answers use the same path as the pane's Allow and Deny buttons, so the approval is recorded. */
export function answerPeek(number: number): void {
  const peek = store.state.peek
  if (!peek) return
  if (!answerPermission(peek.paneId, number)) toast('That prompt is no longer waiting. Check the terminal.')
}

export function focusPeekTerminal(): void {
  const peek = store.state.peek
  const tabId = peek ? derivePanes(store.state).find(view => view.pane.id === peek.paneId)?.primaryTabId : undefined
  if (tabId) getTerminal(tabId)?.focus()
}
