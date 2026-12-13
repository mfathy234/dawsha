import { ipcRenderer } from 'electron'
import { DEVOPS_IPC, type DevopsApi } from '../shared/devops'

export function createDevopsPreload(): DevopsApi {
  return {
    testFakeEnabled: process.env.DAWSHA_TEST_DEVOPS === '1',
    snapshot: refresh => ipcRenderer.invoke(DEVOPS_IPC.snapshot, refresh),
    projects: () => ipcRenderer.invoke(DEVOPS_IPC.projects),
    accounts: () => ipcRenderer.invoke(DEVOPS_IPC.accounts),
    saveToken: (provider, host, token, org) => ipcRenderer.invoke(DEVOPS_IPC.saveToken, provider, host, token, org),
    removeToken: (provider, host, org) => ipcRenderer.invoke(DEVOPS_IPC.removeToken, provider, host, org),
    pullRequest: (ref, includeFiles) => ipcRenderer.invoke(DEVOPS_IPC.pullRequest, ref, includeFiles),
    reviewThreads: ref => ipcRenderer.invoke(DEVOPS_IPC.reviewThreads, ref),
    workItem: (projectId, id) => ipcRenderer.invoke(DEVOPS_IPC.workItem, projectId, id),
    boardItems: (projectId, scope) => ipcRenderer.invoke(DEVOPS_IPC.boardItems, projectId, scope),
    act: (ref, action) => ipcRenderer.invoke(DEVOPS_IPC.act, ref, action),
    worktree: (projectId, source, short) => ipcRenderer.invoke(DEVOPS_IPC.worktree, projectId, source, short)
  }
}
