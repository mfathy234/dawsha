import { ipcRenderer } from 'electron'
import { TESTING_IPC, type TestEvent, type TestingApi } from '../shared/testingIpc'

export function createTestingPreload(): TestingApi {
  return {
    discover: (request) => ipcRenderer.invoke(TESTING_IPC.discover, request),
    run: (request) => ipcRenderer.invoke(TESTING_IPC.run, request),
    cancel: (runId) => ipcRenderer.invoke(TESTING_IPC.cancel, runId),
    coverage: (request) => ipcRenderer.invoke(TESTING_IPC.coverage, request),
    onEvent: (listener) => {
      const handler = (_event: Electron.IpcRendererEvent, payload: TestEvent): void => listener(payload)
      ipcRenderer.on(TESTING_IPC.event, handler)
      return () => ipcRenderer.removeListener(TESTING_IPC.event, handler)
    }
  }
}
