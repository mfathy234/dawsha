import { ipcRenderer } from 'electron'
import { DEBUG_IPC, type DebugApi } from '../shared/debugIpc'
import type { DebugEvent } from '../shared/debug'

export function createDebugPreload(): DebugApi {
  const call = <T>(channel: string, ...args: unknown[]): Promise<T> => ipcRenderer.invoke(channel, ...args)
  return {
    configs: (folder) => call(DEBUG_IPC.configs, folder),
    saveConfig: (folder, input) => call(DEBUG_IPC.saveConfig, folder, input),
    removeConfig: (folder, id) => call(DEBUG_IPC.removeConfig, folder, id),
    selectConfig: (folder, id) => call(DEBUG_IPC.selectConfig, folder, id),
    run: (folder, configId, mode, options) => call(DEBUG_IPC.run, folder, configId, mode, options),
    stop: (appId) => call(DEBUG_IPC.stop, appId),
    stopAll: (folder) => call(DEBUG_IPC.stopAll, folder),
    restart: (appId) => call(DEBUG_IPC.restart, appId),
    apps: () => call(DEBUG_IPC.apps),
    output: (appId) => call(DEBUG_IPC.output, appId),
    stopPortOwner: (pid, port) => call(DEBUG_IPC.stopPortOwner, pid, port),
    trustConfig: (folder, configId, hash) => call(DEBUG_IPC.trustConfig, folder, configId, hash),
    fileSaved: (folder, path) => call(DEBUG_IPC.fileSaved, folder, path),
    toolchains: () => call(DEBUG_IPC.toolchains),
    installToolchain: (id) => call(DEBUG_IPC.installToolchain, id),
    cancelInstall: (id) => call(DEBUG_IPC.cancelInstall, id),
    breakpoints: (folder) => call(DEBUG_IPC.breakpoints, folder),
    setBreakpoints: (folder, file, items) => call(DEBUG_IPC.setBreakpoints, folder, file, items),
    setExceptions: (folder, ids) => call(DEBUG_IPC.setExceptions, folder, ids),
    control: (sessionId, control) => call(DEBUG_IPC.control, sessionId, control),
    stack: (sessionId, start) => call(DEBUG_IPC.stack, sessionId, start),
    scopes: (sessionId, frameId) => call(DEBUG_IPC.scopes, sessionId, frameId),
    variables: (sessionId, ref, start) => call(DEBUG_IPC.variables, sessionId, ref, start),
    evaluate: (sessionId, frameId, expression, context) => call(DEBUG_IPC.evaluate, sessionId, frameId, expression, context),
    onEvent: (listener) => {
      const handler = (_event: Electron.IpcRendererEvent, payload: DebugEvent): void => listener(payload)
      ipcRenderer.on(DEBUG_IPC.event, handler)
      return () => ipcRenderer.removeListener(DEBUG_IPC.event, handler)
    }
  }
}
