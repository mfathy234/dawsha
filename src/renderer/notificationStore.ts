import { toStored } from '../shared/notifications'
import { api } from './api'
import { notificationEntries, restoreNotifications, subscribeNotifications } from './notificationHistory'

const SAVE_DELAY_MS = 2000
let timer: ReturnType<typeof setTimeout> | undefined
let installed = false

function send(): void {
  if (timer === undefined) return
  clearTimeout(timer)
  timer = undefined
  api.appTools.saveNotifications(toStored(notificationEntries()))
}

/** Loads the saved history from its own file, then sends changes to be saved after a quiet moment (and at once on quit). */
export async function installNotificationStore(): Promise<void> {
  if (installed) return
  installed = true
  try {
    restoreNotifications(await api.appTools.loadNotifications())
  } catch (error) {
    console.warn('Could not load the notification history.', error)
  }
  subscribeNotifications(() => {
    clearTimeout(timer)
    timer = setTimeout(send, SAVE_DELAY_MS)
  })
  api.onFlushRequest(() => { send(); return Promise.resolve() })
  window.addEventListener('pagehide', send)
}
