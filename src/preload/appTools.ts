import { ipcRenderer } from 'electron'
import { APP_TOOLS_IPC, type AppToolsApi } from '../shared/appTools'

export function createAppToolsPreload(): AppToolsApi {
  return {
    loadNotifications: () => ipcRenderer.invoke(APP_TOOLS_IPC.notificationsLoad),
    saveNotifications: (list) => ipcRenderer.send(APP_TOOLS_IPC.notificationsSave, list),
    clips: {
      page: (query) => ipcRenderer.invoke(APP_TOOLS_IPC.clipPage, query),
      text: (id) => ipcRenderer.invoke(APP_TOOLS_IPC.clipText, id),
      copy: (id) => ipcRenderer.invoke(APP_TOOLS_IPC.clipCopy, id),
      togglePin: (id) => ipcRenderer.invoke(APP_TOOLS_IPC.clipPin, id),
      remove: (id) => ipcRenderer.invoke(APP_TOOLS_IPC.clipRemove, id),
      clearUnpinned: () => ipcRenderer.invoke(APP_TOOLS_IPC.clipClear),
      note: (text) => ipcRenderer.send(APP_TOOLS_IPC.clipNote, text),
      onChanged: (listener) => {
        const handler = (): void => listener()
        ipcRenderer.on(APP_TOOLS_IPC.clipChanged, handler)
        return () => ipcRenderer.removeListener(APP_TOOLS_IPC.clipChanged, handler)
      }
    }
  }
}
