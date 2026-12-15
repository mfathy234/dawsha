import { ipcRenderer, type IpcRendererEvent } from 'electron'
import { LSP_IPC, type LspApi } from '../shared/lspIpc'

function subscribe<T>(channel: string, listener: (value: T) => void): () => void {
  const handler = (_event: IpcRendererEvent, value: T): void => listener(value)
  ipcRenderer.on(channel, handler)
  return () => { ipcRenderer.removeListener(channel, handler) }
}

export function createLspPreload(): LspApi {
  return {
    open: (request) => ipcRenderer.invoke(LSP_IPC.open, request),
    change: (request) => { ipcRenderer.send(LSP_IPC.change, request) },
    close: (request) => { ipcRenderer.send(LSP_IPC.close, request) },
    request: (request) => ipcRenderer.invoke(LSP_IPC.request, request),
    cancel: (requestId) => { ipcRenderer.send(LSP_IPC.cancel, requestId) },
    state: (folder, path) => ipcRenderer.invoke(LSP_IPC.state, folder, path),
    restart: (folder, path) => ipcRenderer.invoke(LSP_IPC.restart, folder, path),
    install: () => ipcRenderer.invoke(LSP_IPC.install),
    workspaceTypescript: (folder, action) => ipcRenderer.invoke(LSP_IPC.workspaceTypescript, folder, action),
    onDiagnostics: (listener) => subscribe(LSP_IPC.diagnostics, listener),
    onState: (listener) => subscribe(LSP_IPC.stateChanged, listener)
  }
}
