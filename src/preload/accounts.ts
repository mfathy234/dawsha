import { ipcRenderer } from 'electron'
import { ACCOUNTS_IPC, type AccountsApi, type AccountsReport, type AccountSuggestion } from '../shared/accounts'

function subscribe<T>(channel: string, listener: (value: T) => void): () => void {
  const handler = (_event: Electron.IpcRendererEvent, value: T): void => listener(value)
  ipcRenderer.on(channel, handler)
  return () => ipcRenderer.removeListener(channel, handler)
}

export function createAccountsPreload(): AccountsApi {
  return {
    list: () => ipcRenderer.invoke(ACCOUNTS_IPC.list),
    saveCurrent: () => ipcRenderer.invoke(ACCOUNTS_IPC.saveCurrent),
    switchTo: (id) => ipcRenderer.invoke(ACCOUNTS_IPC.switchTo, id),
    update: (id, patch) => ipcRenderer.invoke(ACCOUNTS_IPC.update, id, patch),
    reorder: (ids) => ipcRenderer.invoke(ACCOUNTS_IPC.reorder, ids),
    remove: (id) => ipcRenderer.invoke(ACCOUNTS_IPC.remove, id),
    beginAdd: (replaceId) => ipcRenderer.invoke(ACCOUNTS_IPC.beginAdd, replaceId ?? null),
    cancelAdd: () => ipcRenderer.invoke(ACCOUNTS_IPC.cancelAdd),
    refreshLimits: () => ipcRenderer.invoke(ACCOUNTS_IPC.refreshLimits),
    onChanged: (listener) => subscribe<AccountsReport>(ACCOUNTS_IPC.changed, listener),
    onSuggestion: (listener) => subscribe<AccountSuggestion>(ACCOUNTS_IPC.suggestion, listener)
  }
}
