import { onAreaShutdown } from './areaShutdown'
import { app, dialog, ipcMain, utilityProcess, type BrowserWindow } from 'electron'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { HostReply } from './db/protocol'
import { ConnectionStore } from './db/connectionStore'
import { createDbService } from './db/dbService'
import { createHostClient, type HostProcess } from './db/hostClient'
import { QueryHistory } from './db/queryHistory'
import { SavedQueries } from './db/queryStore'
import { EXPORT_EXTENSIONS, EXPORT_LABELS, exportFileName, isExportFormat, MAX_EXPORT_CHARS } from '../shared/dbExport'
import { devPorts } from './devPortsService'
import { secretCipher } from './secretCipher'
import { docker } from './serviceResources'
import type { DbOutcome } from '../shared/dbConnections'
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
    saved: new SavedQueries(join(dataDir, 'db-saved-queries.json'), secretCipher),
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
  // Databases power-ups: explain, saved queries, export to file.
  ipcMain.handle(IPC.dbExplain, guard((id: unknown, sql: unknown, database: unknown) => service.explain(id, sql, database), denied))
  ipcMain.handle(IPC.dbSavedList, guard((id: unknown) => service.savedList(id), denied))
  ipcMain.handle(IPC.dbSavedSave, guard((id: unknown, name: unknown, sql: unknown, idToUpdate: unknown) => service.savedSave(id, name, sql, idToUpdate), denied))
  ipcMain.handle(IPC.dbSavedRemove, guard((id: unknown, queryId: unknown) => service.savedRemove(id, queryId), denied))
  ipcMain.handle(IPC.dbExportFile, guard(async (suggestedName: unknown, format: unknown, text: unknown): Promise<DbOutcome<{ canceled: boolean; path?: string }>> => {
    if (!isExportFormat(format) || typeof text !== 'string' || text.length > MAX_EXPORT_CHARS) return { ok: false, error: 'These rows could not be exported.' }
    const parent = getWindow()
    const options = {
      title: 'Export rows',
      defaultPath: exportFileName(typeof suggestedName === 'string' ? suggestedName : '', format),
      filters: [{ name: EXPORT_LABELS[format], extensions: [EXPORT_EXTENSIONS[format]] }]
    }
    const picked = await (parent && !parent.isDestroyed() ? dialog.showSaveDialog(parent, options) : dialog.showSaveDialog(options))
    if (picked.canceled || !picked.filePath) return { ok: true, canceled: true }
    try {
      await writeFile(picked.filePath, text, 'utf8')
      return { ok: true, canceled: false, path: picked.filePath }
    } catch (error) { return { ok: false, error: `Could not save the file: ${(error as Error).message}` } as const }
  }, denied))
  onAreaShutdown('database connections', () => service.dispose())
}
