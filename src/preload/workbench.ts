import { ipcRenderer } from 'electron'
import { WORKBENCH_IPC, type WorkbenchApi } from '../shared/workbenchIpc'

export function createWorkbenchPreload(): WorkbenchApi {
  return {
    readFile: (folder, path, encoding) => ipcRenderer.invoke(WORKBENCH_IPC.readFile, folder, path, encoding),
    readHead: (folder, path, encoding) => ipcRenderer.invoke(WORKBENCH_IPC.readHead, folder, path, encoding),
    writeFile: (folder, path, text, expectedMtime, encoding, sourceEncoding) => ipcRenderer.invoke(WORKBENCH_IPC.writeFile, folder, path, text, expectedMtime, encoding, sourceEncoding)
  }
}
