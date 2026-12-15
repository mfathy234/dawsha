import type { NotificationAction, NotificationTarget } from '../shared/notifications'
import { focusPaneFromNotification, showView } from './actions'
import { store } from './state'

/** The jump a stored target stands for; a pane that is gone makes it unavailable. */
export function actionForTarget(target: NotificationTarget): NotificationAction {
  if (target.type === 'pane') {
    const { paneId } = target
    return { label: 'Go to session', run: () => focusPaneFromNotification(paneId), valid: () => store.state.panes.some((pane) => pane.id === paneId) }
  }
  return { label: 'Open', run: () => showView(target.view) }
}
