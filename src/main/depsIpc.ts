import { ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { DEPS_IPC, type DepsOutput } from '../shared/depsApi'
import { DepsService } from './depsService'
import { defaultRunner } from './depsRunner'

const NOT_PROJECT = 'This folder is not one of your projects.'

/** Dependency-update handlers of the Files panel. Returns a function that stops everything still running. */
export function registerDepsIpc(getWindow: () => BrowserWindow | null, known: (folder: unknown) => Promise<string | null>): () => void {
  const service = new DepsService(defaultRunner(), (event: DepsOutput) => {
    const window = getWindow()
    if (window && !window.isDestroyed() && !window.webContents.isDestroyed()) window.webContents.send(DEPS_IPC.output, event)
  })
  const fromApp = (event: IpcMainInvokeEvent): boolean => {
    const window = getWindow()
    return !!window && !window.isDestroyed() && event.sender === window.webContents && event.senderFrame === window.webContents.mainFrame
  }
  const projectId = (value: unknown): string | null => (typeof value === 'string' && value.length > 0 && value.length < 400 ? value : null)

  ipcMain.handle(DEPS_IPC.scan, async (event, folder: unknown) => {
    const root = fromApp(event) ? await known(folder) : null
    return root ? { ok: true, projects: await service.scan(root) } : { ok: false, error: NOT_PROJECT }
  })
  ipcMain.handle(DEPS_IPC.cached, async (event, request: { folder?: unknown; projectId?: unknown }) => {
    const root = fromApp(event) ? await known(request?.folder) : null
    const id = projectId(request?.projectId)
    return root && id ? service.cached(root, id) : null
  })
  ipcMain.handle(DEPS_IPC.check, async (event, request: { folder?: unknown; projectId?: unknown }) => {
    const root = fromApp(event) ? await known(request?.folder) : null
    const id = projectId(request?.projectId)
    return root && id ? service.check(root, id) : { ok: false, error: NOT_PROJECT }
  })
  ipcMain.handle(DEPS_IPC.cancel, async (event, request: { folder?: unknown; projectId?: unknown }) => {
    const root = fromApp(event) ? await known(request?.folder) : null
    const id = projectId(request?.projectId)
    if (root && id) service.cancel(root, id)
  })
  ipcMain.handle(DEPS_IPC.update, async (event, request: { folder?: unknown; projectId?: unknown; packages?: unknown }) => {
    const root = fromApp(event) ? await known(request?.folder) : null
    const id = projectId(request?.projectId)
    const packages = Array.isArray(request?.packages) ? request.packages.filter((item): item is { name: string; version: string } => !!item && typeof item.name === 'string' && typeof item.version === 'string').slice(0, 200) : []
    return root && id ? service.update(root, id, packages) : { ok: false, error: NOT_PROJECT }
  })
  return () => service.closeAll()
}
