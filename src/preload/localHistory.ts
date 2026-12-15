import { ipcRenderer } from 'electron'
import { LOCAL_HISTORY_IPC, type LocalHistoryApi } from '../shared/localHistoryIpc'

export function createLocalHistoryPreload(): LocalHistoryApi {
  return {
    list: (request) => ipcRenderer.invoke(LOCAL_HISTORY_IPC.list, request),
    read: (request) => ipcRenderer.invoke(LOCAL_HISTORY_IPC.read, request),
    snapshot: (request) => ipcRenderer.invoke(LOCAL_HISTORY_IPC.snapshot, request)
  }
}
