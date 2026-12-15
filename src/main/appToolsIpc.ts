import { ipcMain, type BrowserWindow } from 'electron'
import { join } from 'node:path'
import { APP_TOOLS_IPC } from '../shared/appTools'
import { sanitizeStoredNotifications, type StoredNotification } from '../shared/notifications'
import { DataFile } from './dataFile'

const fromAppWindow = (window: BrowserWindow | null, event: Electron.IpcMainEvent | Electron.IpcMainInvokeEvent): boolean =>
  !!window && !window.isDestroyed() && event.sender === window.webContents && event.senderFrame === window.webContents.mainFrame

/** The notification center's history, kept in its own file. Returns the quit-time flush. */
export function registerAppToolsIpc(getWindow: () => BrowserWindow | null, userData: string): () => void {
  const notifications = new DataFile<StoredNotification[]>(join(userData, 'notification-history.json'), {
    encode: (list) => JSON.stringify(list),
    decode: (raw) => sanitizeStoredNotifications(JSON.parse(raw.toString('utf8')))
  })
  ipcMain.handle(APP_TOOLS_IPC.notificationsLoad, async (event) => (fromAppWindow(getWindow(), event) ? (await notifications.load()) ?? [] : []))
  ipcMain.on(APP_TOOLS_IPC.notificationsSave, (event, list: unknown) => {
    if (fromAppWindow(getWindow(), event)) notifications.save(sanitizeStoredNotifications(list))
  })
  return () => notifications.flushSync()
}
