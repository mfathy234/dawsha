import { dialog, ipcMain, type BrowserWindow } from 'electron'
import { IPC } from '../shared/ipc'
import { createServiceLogFiles, suggestLog } from './serviceLogFiles'
import { devPorts } from './devPortsService'
import { createContainerFollower } from './containerFollow'
import { readContainerLog } from './serviceResources'
import { liveRequests } from './liveRequests'

export function registerServiceLogIpc(getWindow: () => BrowserWindow | null): void {
  const serviceLogs = createServiceLogFiles()
  const logOwner = (event: Electron.IpcMainInvokeEvent) => {
    const owner = getWindow()
    return owner && !owner.isDestroyed() && event.sender === owner.webContents &&
      event.senderFrame === owner.webContents.mainFrame ? owner : null
  }
  const requests = liveRequests()
  const follower = createContainerFollower()
  ipcMain.handle(IPC.liveRequests, (event, pid: number, port: number, started: number) =>
    logOwner(event) ? requests.read(pid, port, started) : { output: '', active: false, closed: true })
  ipcMain.handle(IPC.stopLiveRequests, event => { if (logOwner(event)) requests.stop() })
  ipcMain.handle(IPC.containerLog, (event, id: unknown) =>
    logOwner(event) ? readContainerLog(id) : { output: '', error: 'Log access denied.' })
  ipcMain.handle(IPC.pickServiceLog, async (event, pid?: number, port?: number) => {
    const owner = logOwner(event)
    if (!owner) return null
    let defaultPath: string | undefined
    if (Number.isInteger(pid) && Number.isInteger(port)) {
      const result = await devPorts.read()
      const listener = result.ok && result.ports.find(p => p.pid === pid && p.port === port && !p.noise)
      if (listener) defaultPath = await suggestLog(listener.command)
    }
    if (logOwner(event) !== owner) return null
    const result = await dialog.showOpenDialog(owner, {
      defaultPath,
      title: 'Choose a service log file',
      properties: ['openFile', 'dontAddToRecent', 'noResolveAliases']
    })
    if (result.canceled || !result.filePaths[0] || logOwner(event) !== owner) return null
    return serviceLogs.select(event.sender.id, result.filePaths[0])
  })
  ipcMain.handle(IPC.releaseServiceLog, (event, id: unknown) => {
    if (logOwner(event)) serviceLogs.release(event.sender.id, id)
  })
  ipcMain.handle(IPC.containerFollow, (event, id: unknown, cursor: unknown) =>
    logOwner(event) ? follower.read(id, cursor) : { output: '', cursor: 0, closed: true, error: 'Log access denied.' })
  ipcMain.handle(IPC.stopContainerFollow, event => { if (logOwner(event)) follower.stop() })
  ipcMain.handle(IPC.readServiceLogFrom, (event, id: unknown, offset: unknown) =>
    logOwner(event) ? serviceLogs.readNew(event.sender.id, id, offset) : { output: '', offset: 0, reset: true, error: 'Log access denied.' })
  ipcMain.handle(IPC.readServiceLog, (event, id: unknown) =>
    logOwner(event) ? serviceLogs.read(event.sender.id, id) : { output: '', error: 'Log access denied.' })
}
