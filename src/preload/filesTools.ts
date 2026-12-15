import { ipcRenderer } from 'electron'
import { DEPS_IPC, type DepsOutput } from '../shared/depsApi'
import { TOOLS_IPC, type FilesToolsApi } from '../shared/filesTools'
import type { BrowserState } from '../shared/browserPane'

export function createFilesToolsPreload(): FilesToolsApi {
  return {
    deps: {
      scan: (folder) => ipcRenderer.invoke(DEPS_IPC.scan, folder),
      cached: (request) => ipcRenderer.invoke(DEPS_IPC.cached, request),
      check: (request) => ipcRenderer.invoke(DEPS_IPC.check, request),
      cancel: (request) => ipcRenderer.invoke(DEPS_IPC.cancel, request),
      update: (request) => ipcRenderer.invoke(DEPS_IPC.update, request),
      onOutput: (listener) => {
        const handler = (_event: Electron.IpcRendererEvent, output: DepsOutput): void => listener(output)
        ipcRenderer.on(DEPS_IPC.output, handler)
        return () => ipcRenderer.removeListener(DEPS_IPC.output, handler)
      }
    },
    readConfig: (folder) => ipcRenderer.invoke(TOOLS_IPC.configRead, folder),
    revealConfig: (request) => ipcRenderer.invoke(TOOLS_IPC.configReveal, request),
    pullRequest: ((request: unknown) => ipcRenderer.invoke(TOOLS_IPC.pr, request)) as FilesToolsApi['pullRequest'],
    browser: (command) => ipcRenderer.invoke(TOOLS_IPC.browser, command),
    browserShot: () => ipcRenderer.invoke(TOOLS_IPC.browserShot),
    browserErrors: () => ipcRenderer.invoke(TOOLS_IPC.browserErrors),
    browserPick: () => ipcRenderer.invoke(TOOLS_IPC.browserPick),
    onBrowserState: (listener) => {
      const handler = (_event: Electron.IpcRendererEvent, state: BrowserState): void => listener(state)
      ipcRenderer.on(TOOLS_IPC.browserState, handler)
      return () => ipcRenderer.removeListener(TOOLS_IPC.browserState, handler)
    }
  }
}
