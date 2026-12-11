import { ipcRenderer } from 'electron'
import { DEVOPS_IPC, type DevopsApi } from '../shared/devops'

export function createDevopsPreload(): DevopsApi {
  return {
    snapshot: refresh => ipcRenderer.invoke(DEVOPS_IPC.snapshot, refresh),
    projects: () => ipcRenderer.invoke(DEVOPS_IPC.projects),
    accounts: () => ipcRenderer.invoke(DEVOPS_IPC.accounts),
    saveToken: (provider, host, token) => ipcRenderer.invoke(DEVOPS_IPC.saveToken, provider, host, token),
    pullRequest: ref => ipcRenderer.invoke(DEVOPS_IPC.pullRequest, ref),
    workItem: (projectId, id) => ipcRenderer.invoke(DEVOPS_IPC.workItem, projectId, id),
    act: (ref, action) => ipcRenderer.invoke(DEVOPS_IPC.act, ref, action),
    worktree: (projectId, source, short) => ipcRenderer.invoke(DEVOPS_IPC.worktree, projectId, source, short)
  }
}
