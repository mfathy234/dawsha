import { onAreaShutdown } from './areaShutdown'
import { app, dialog } from 'electron'
import { join } from 'node:path'
import { PROFILER_IPC, type ProfilerToolName } from '../shared/profilerIpc'
import { handleOwned, type AreaIpcContext } from './areaContext'
import { defaultBackend } from './profiler/backend'
import { workerParser } from './profiler/parseHost'
import { ProfilerService } from './profiler/service'
import { resolveSource } from './profiler/sourceResolve'
import { testHook } from './testHooks'

const NOT_PROJECT = 'This folder is not one of your projects.'
const pid = (value: unknown): number => (typeof value === 'number' ? value : 0)
const text = (value: unknown): string => (typeof value === 'string' ? value.slice(0, 200) : '')

/** Profiler handlers. Nothing starts at registration: tools run only when the Profiler panel asks. */
export function registerProfilerIpc(context: AreaIpcContext): void {
  let service: ProfilerService | null = null
  const get = (): ProfilerService => {
    if (!service) {
      service = new ProfilerService(defaultBackend(), join(app.getPath('userData'), 'profiler'), Date.now, workerParser())
      const created = service
      onAreaShutdown('profiler', () => created.closeAll())
    }
    return service
  }
  handleOwned(context, PROFILER_IPC.status, () => get().status())
  handleOwned(context, PROFILER_IPC.install, (_event, tool: ProfilerToolName) => get().install(tool))
  handleOwned(context, PROFILER_IPC.processes, async (_event, folder: unknown) => (await context.known(folder)) ? get().processes() : { ok: false, error: NOT_PROJECT })
  handleOwned(context, PROFILER_IPC.countersStart, (_event, target: unknown) => get().countersStart(pid(target)))
  handleOwned(context, PROFILER_IPC.countersRead, (_event, after: unknown) => get().countersRead(typeof after === 'number' ? after : 0))
  handleOwned(context, PROFILER_IPC.countersStop, () => (service ? service.countersStop() : undefined))
  handleOwned(context, PROFILER_IPC.recordStart, async (_event, request: { folder?: unknown; pid?: unknown; name?: unknown }) => (await context.known(request?.folder)) ? get().recordStart(pid(request.pid), text(request.name)) : { ok: false, error: NOT_PROJECT })
  handleOwned(context, PROFILER_IPC.recordStop, () => get().recordStop())
  handleOwned(context, PROFILER_IPC.recordCancel, () => get().recordCancel())
  handleOwned(context, PROFILER_IPC.traces, () => get().traces())
  handleOwned(context, PROFILER_IPC.openTrace, (_event, id: unknown) => get().openTrace(text(id)))
  handleOwned(context, PROFILER_IPC.heapTake, (_event, request: { pid?: unknown; name?: unknown }) => get().heapTake(pid(request?.pid), text(request?.name)))
  handleOwned(context, PROFILER_IPC.heapList, () => get().heapList())
  handleOwned(context, PROFILER_IPC.heapDiff, (_event, request: { before?: unknown; after?: unknown }) => get().heapDiff(text(request?.before), text(request?.after)))
  handleOwned(context, PROFILER_IPC.exportTrace, async (_event, request: { id?: unknown; what?: unknown }) => {
    const what = request?.what === 'hot' ? 'hot' : 'trace'
    const id = text(request?.id)
    let target = testHook('DAWSHA_PROFILER_EXPORT_TO') ?? ''
    if (!target) {
      const window = context.window()
      const options = { title: what === 'hot' ? 'Export hot spots' : 'Export trace', defaultPath: `${id}${what === 'hot' ? '.csv' : '.speedscope.json'}` }
      const picked = window ? await dialog.showSaveDialog(window, options) : await dialog.showSaveDialog(options)
      if (picked.canceled || !picked.filePath) return { ok: false, cancelled: true, error: 'Export cancelled.' }
      target = picked.filePath
    }
    const done = await get().exportTo(id, what, target)
    return done.ok ? { ok: true, path: target } : done
  })
  handleOwned(context, PROFILER_IPC.resolveSource, async (_event, request: { folder?: unknown; frame?: unknown }) => {
    const root = await context.known(request?.folder)
    return root ? resolveSource(root, text(request.frame)) : null
  })
}
