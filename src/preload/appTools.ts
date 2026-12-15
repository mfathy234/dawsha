import { ipcRenderer } from 'electron'
import { APP_TOOLS_IPC, type AppToolsApi } from '../shared/appTools'

export function createAppToolsPreload(): AppToolsApi {
  return {
    loadNotifications: () => ipcRenderer.invoke(APP_TOOLS_IPC.notificationsLoad),
    saveNotifications: (list) => ipcRenderer.send(APP_TOOLS_IPC.notificationsSave, list)
  }
}
