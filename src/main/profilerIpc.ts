import { app, ipcMain } from 'electron'
import { join } from 'node:path'
import { PROFILER_IPC, type ProfilerToolName } from '../shared/profilerIpc'
import type { AreaIpcContext } from './areaContext'
import { defaultBackend } from './profiler/backend'
import { ProfilerService } from './profiler/service'
import { resolveSource } from './profiler/sourceResolve'

const NOT_PROJECT = 'This folder is not one of your projects.'
const pid = (value: unknown): number => (typeof value === 'number' ? value : 0)
const text = (value: unknown): string => (typeof value === 'string' ? value.slice(0, 200) : '')

/** Profiler handlers. Nothing starts at registration: tools run only when the Profiler panel asks. */
export function registerProfilerIpc(context: AreaIpcContext): void {
  let service: ProfilerService | null = null
  const get = (): ProfilerService => {
    if (!service) {
      service = new ProfilerService(defaultBackend(), join(app.getPath('userData'), 'profiler'))
      const created = service
      app.once('before-quit', () => void created.closeAll())
    }
    return service
  }
  ipcMain.handle(PROFILER_IPC.status, () => get().status())
  ipcMain.handle(PROFILER_IPC.install, (_event, tool: ProfilerToolName) => get().install(tool))
  ipcMain.handle(PROFILER_IPC.processes, async (_event, folder: unknown) => (await context.known(folder)) ? get().processes() : { ok: false, error: NOT_PROJECT })
  ipcMain.handle(PROFILER_IPC.countersStart, (_event, target: unknown) => get().countersStart(pid(target)))
  ipcMain.handle(PROFILER_IPC.countersRead, (_event, after: unknown) => get().countersRead(typeof after === 'number' ? after : 0))
  ipcMain.handle(PROFILER_IPC.countersStop, () => (service ? service.countersStop() : undefined))
  ipcMain.handle(PROFILER_IPC.recordStart, async (_event, request: { folder?: unknown; pid?: unknown; name?: unknown }) => (await context.known(request?.folder)) ? get().recordStart(pid(request.pid), text(request.name)) : { ok: false, error: NOT_PROJECT })
  ipcMain.handle(PROFILER_IPC.recordStop, () => get().recordStop())
  ipcMain.handle(PROFILER_IPC.recordCancel, () => get().recordCancel())
  ipcMain.handle(PROFILER_IPC.traces, () => get().traces())
  ipcMain.handle(PROFILER_IPC.openTrace, (_event, id: unknown) => get().openTrace(text(id)))
  ipcMain.handle(PROFILER_IPC.heapTake, (_event, request: { pid?: unknown; name?: unknown }) => get().heapTake(pid(request?.pid), text(request?.name)))
  ipcMain.handle(PROFILER_IPC.heapList, () => get().heapList())
  ipcMain.handle(PROFILER_IPC.heapDiff, (_event, request: { before?: unknown; after?: unknown }) => get().heapDiff(text(request?.before), text(request?.after)))
  ipcMain.handle(PROFILER_IPC.resolveSource, async (_event, request: { folder?: unknown; frame?: unknown }) => {
    const root = await context.known(request?.folder)
    return root ? resolveSource(root, text(request.frame)) : null
  })
}
