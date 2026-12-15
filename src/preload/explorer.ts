import { ipcRenderer } from 'electron'
import { EXPLORER_IPC, type ExplorerApi } from '../shared/explorerIpc'

export function createExplorerPreload(): ExplorerApi {
  return {
    list: (folder, showIgnored) => ipcRenderer.invoke(EXPLORER_IPC.list, folder, showIgnored),
    probe: (folder, paths) => ipcRenderer.invoke(EXPLORER_IPC.probe, folder, paths),
    create: (folder, path, kind) => ipcRenderer.invoke(EXPLORER_IPC.create, folder, path, kind),
    move: (folder, from, to) => ipcRenderer.invoke(EXPLORER_IPC.move, folder, from, to)
  }
}
