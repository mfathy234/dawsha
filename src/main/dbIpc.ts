import { onAreaShutdown } from './areaShutdown'
import { app, ipcMain, utilityProcess, type BrowserWindow } from 'electron'
import { join } from 'node:path'
import type { HostReply } from './db/protocol'
import { ConnectionStore } from './db/connectionStore'
import { createDbService } from './db/dbService'
import { createHostClient, type HostProcess } from './db/hostClient'
import { QueryHistory } from './db/queryHistory'
import { devPorts } from './devPortsService'
import { secretCipher } from './secretCipher'
import { docker } from './serviceResources'
import { IPC } from '../shared/ipc'

function forkHost(): HostProcess {
  const child = utilityProcess.fork(join(__dirname, 'dbHost.js'), [], { serviceName: 'Dawsha Databases', stdio: 'ignore' })
  return {
    postMessage: (message) => child.postMessage(message),
    onMessage: (listener) => { child.on('message', (message: HostReply) => listener(message)) },
    onExit: (listener) => { child.once('exit', listener); child.once('error', listener) },
    kill: () => { child.kill() }
  }
}

/** Database connections, the explorer and the SQL runner. Every driver runs in a utility process forked on first use. */
export function registerDbIpc(getWindow: () => BrowserWindow | null): void {
  const dataDir = app.getPath('userData')
  const service = createDbService({
    store: new ConnectionStore(join(dataDir, 'db-connections.json'), secretCipher),
    host: createHostClient(forkHost),
    history: new QueryHistory(join(dataDir, 'db-query-history.json'), undefined, secretCipher),
    async listeningPorts() {
      const result = await devPorts.read()
      return result.ok ? result.ports.filter((port) => port.host !== 'other').map((port) => port.port) : []
    },
    async containers() { return (await docker()).containers }
  })
  const owner = (event: Electron.IpcMainInvokeEvent) => {
    const win = getWindow()
    return !!win && !win.isDestroyed() && event.sender === win.webContents && event.senderFrame === win.webContents.mainFrame
  }
  const denied = { ok: false, error: 'Database access denied.' } as const
  const guard = <A extends unknown[], R>(handler: (...args: A) => Promise<R> | R, fallback: R) =>
    (event: Electron.IpcMainInvokeEvent, ...args: A) => (owner(event) ? handler(...args) : fallback)

  ipcMain.handle(IPC.dbList, guard(() => service.list(), []))
  ipcMain.handle(IPC.dbSave, guard((input: unknown) => service.save(input), denied))
  ipcMain.handle(IPC.dbTest, guard((input: unknown) => service.test(input), denied))
  ipcMain.handle(IPC.dbRemove, guard((id: unknown) => service.remove(id), false))
  ipcMain.handle(IPC.dbDiscover, guard(() => service.discover(), []))
  ipcMain.handle(IPC.dbDatabases, guard((id: unknown) => service.databases(id), denied))
  ipcMain.handle(IPC.dbSchemas, guard((id: unknown, database: unknown) => service.schemas(id, database), denied))
  ipcMain.handle(IPC.dbTables, guard((id: unknown, schema: unknown, filter: unknown, database: unknown) => service.tables(id, schema, filter, database), denied))
  ipcMain.handle(IPC.dbColumns, guard((id: unknown, schema: unknown, table: unknown, database: unknown) => service.columns(id, schema, table, database), denied))
  ipcMain.handle(IPC.dbPreview, guard((id: unknown, schema: unknown, table: unknown, database: unknown) => service.preview(id, schema, table, database), denied))
  ipcMain.handle(IPC.dbQuery, guard((id: unknown, sql: unknown, allowWrite: unknown, database: unknown) => service.query(id, sql, allowWrite, database), denied))
  ipcMain.handle(IPC.dbEditInfo, guard((id: unknown, schema: unknown, table: unknown, database: unknown) => service.editInfo(id, schema, table, database), denied))
  ipcMain.handle(IPC.dbApply, guard((id: unknown, schema: unknown, table: unknown, changes: unknown, database: unknown) => service.apply(id, schema, table, changes, database), denied))
  ipcMain.handle(IPC.dbCancel, guard(() => service.cancel(), undefined))
  ipcMain.handle(IPC.dbHistory, guard((id: unknown) => service.history(id), []))
  ipcMain.handle(IPC.dbClearHistory, guard((id: unknown) => service.clearHistory(id), undefined))
  onAreaShutdown('database connections', () => service.dispose())
}
