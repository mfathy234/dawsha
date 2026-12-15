import type { StoredNotification } from './notifications'

export const APP_TOOLS_IPC = {
  notificationsLoad: 'app-tools:notifications-load',
  notificationsSave: 'app-tools:notifications-save'
} as const

export interface AppToolsApi {
  loadNotifications(): Promise<StoredNotification[]>
  saveNotifications(list: StoredNotification[]): void
}
