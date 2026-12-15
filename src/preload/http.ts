import { ipcRenderer } from 'electron'
import type { HttpApi } from '../shared/http/api'
import { HTTP_IPC } from '../shared/http/ipc'

function subscribe<T extends unknown[]>(channel: string, listener: (...args: T) => void): () => void {
  const handler = (_event: Electron.IpcRendererEvent, ...args: unknown[]): void => listener(...args as T)
  ipcRenderer.on(channel, handler)
  return () => { ipcRenderer.removeListener(channel, handler) }
}

export function createHttpPreload(): HttpApi {
  return {
    load: (...args) => ipcRenderer.invoke(HTTP_IPC.load, ...args),
    saveCollection: (...args) => ipcRenderer.invoke(HTTP_IPC.saveCollection, ...args),
    deleteCollection: (...args) => ipcRenderer.invoke(HTTP_IPC.deleteCollection, ...args),
    saveFolder: (...args) => ipcRenderer.invoke(HTTP_IPC.saveFolder, ...args),
    deleteFolder: (...args) => ipcRenderer.invoke(HTTP_IPC.deleteFolder, ...args),
    saveRequest: (...args) => ipcRenderer.invoke(HTTP_IPC.saveRequest, ...args),
    deleteRequest: (...args) => ipcRenderer.invoke(HTTP_IPC.deleteRequest, ...args),
    move: (...args) => ipcRenderer.invoke(HTTP_IPC.move, ...args),
    saveEnvironment: (...args) => ipcRenderer.invoke(HTTP_IPC.saveEnvironment, ...args),
    deleteEnvironment: (...args) => ipcRenderer.invoke(HTTP_IPC.deleteEnvironment, ...args),
    saveGlobals: (...args) => ipcRenderer.invoke(HTTP_IPC.saveGlobals, ...args),
    setActiveEnvironment: (...args) => ipcRenderer.invoke(HTTP_IPC.setActiveEnvironment, ...args),
    revealSecret: (...args) => ipcRenderer.invoke(HTTP_IPC.revealSecret, ...args),
    send: (...args) => ipcRenderer.invoke(HTTP_IPC.send, ...args),
    cancel: (...args) => ipcRenderer.invoke(HTTP_IPC.cancel, ...args),
    history: (...args) => ipcRenderer.invoke(HTTP_IPC.history, ...args),
    listRuns: (...args) => ipcRenderer.invoke(HTTP_IPC.listRuns, ...args),
    getRun: (...args) => ipcRenderer.invoke(HTTP_IPC.getRun, ...args),
    describeVariables: (...args) => ipcRenderer.invoke(HTTP_IPC.describeVariables, ...args),
    historyResponse: (...args) => ipcRenderer.invoke(HTTP_IPC.historyResponse, ...args),
    clearHistory: (...args) => ipcRenderer.invoke(HTTP_IPC.clearHistory, ...args),
    cookies: (...args) => ipcRenderer.invoke(HTTP_IPC.cookies, ...args),
    clearCookies: (...args) => ipcRenderer.invoke(HTTP_IPC.clearCookies, ...args),
    fetchOAuthToken: (...args) => ipcRenderer.invoke(HTTP_IPC.fetchOAuthToken, ...args),
    parseCurl: (...args) => ipcRenderer.invoke(HTTP_IPC.parseCurl, ...args),
    snippet: (...args) => ipcRenderer.invoke(HTTP_IPC.snippet, ...args),
    importFrom: (...args) => ipcRenderer.invoke(HTTP_IPC.importFrom, ...args),
    exportCollection: (...args) => ipcRenderer.invoke(HTTP_IPC.exportCollection, ...args),
    pickFile: (...args) => ipcRenderer.invoke(HTTP_IPC.pickFile, ...args),
    saveFile: (...args) => ipcRenderer.invoke(HTTP_IPC.saveFile, ...args),
    loadTabs: (...args) => ipcRenderer.invoke(HTTP_IPC.loadTabs, ...args),
    saveTabs: (...args) => ipcRenderer.invoke(HTTP_IPC.saveTabs, ...args),
    startRun: (...args) => ipcRenderer.invoke(HTTP_IPC.startRun, ...args),
    stopRun: (...args) => ipcRenderer.invoke(HTTP_IPC.stopRun, ...args),
    onRunProgress: listener => subscribe(HTTP_IPC.onRunProgress, listener),
    mocks: (...args) => ipcRenderer.invoke(HTTP_IPC.mocks, ...args),
    saveMock: (...args) => ipcRenderer.invoke(HTTP_IPC.saveMock, ...args),
    startMock: (...args) => ipcRenderer.invoke(HTTP_IPC.startMock, ...args),
    stopMock: (...args) => ipcRenderer.invoke(HTTP_IPC.stopMock, ...args),
    deleteMock: (...args) => ipcRenderer.invoke(HTTP_IPC.deleteMock, ...args),
    mockLog: (...args) => ipcRenderer.invoke(HTTP_IPC.mockLog, ...args),
    onMockHit: listener => subscribe(HTTP_IPC.onMockHit, listener),
    wsConnect: (...args) => ipcRenderer.invoke(HTTP_IPC.wsConnect, ...args),
    wsSend: (...args) => ipcRenderer.invoke(HTTP_IPC.wsSend, ...args),
    wsClose: (...args) => ipcRenderer.invoke(HTTP_IPC.wsClose, ...args),
    onWsEvent: listener => subscribe(HTTP_IPC.onWsEvent, listener),
    approvals: (...args) => ipcRenderer.invoke(HTTP_IPC.approvals, ...args),
    answerApproval: (...args) => ipcRenderer.invoke(HTTP_IPC.answerApproval, ...args),
    onApproval: listener => subscribe(HTTP_IPC.onApproval, listener),
    onHistory: listener => subscribe(HTTP_IPC.onHistory, listener),
    onWorkspaceChanged: listener => subscribe(HTTP_IPC.onWorkspaceChanged, listener),
    settings: (...args) => ipcRenderer.invoke(HTTP_IPC.settings, ...args),
    saveSettings: (...args) => ipcRenderer.invoke(HTTP_IPC.saveSettings, ...args)
  }
}
