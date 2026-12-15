import { ipcRenderer } from 'electron'
import { PROFILER_IPC, type ProfilerApi } from '../shared/profilerIpc'

export function createProfilerPreload(): ProfilerApi {
  return {
    status: () => ipcRenderer.invoke(PROFILER_IPC.status),
    install: (tool) => ipcRenderer.invoke(PROFILER_IPC.install, tool),
    processes: (folder) => ipcRenderer.invoke(PROFILER_IPC.processes, folder),
    countersStart: (pid) => ipcRenderer.invoke(PROFILER_IPC.countersStart, pid),
    countersRead: (afterSeq) => ipcRenderer.invoke(PROFILER_IPC.countersRead, afterSeq),
    countersStop: () => ipcRenderer.invoke(PROFILER_IPC.countersStop),
    recordStart: (request) => ipcRenderer.invoke(PROFILER_IPC.recordStart, request),
    recordStop: () => ipcRenderer.invoke(PROFILER_IPC.recordStop),
    recordCancel: () => ipcRenderer.invoke(PROFILER_IPC.recordCancel),
    traces: () => ipcRenderer.invoke(PROFILER_IPC.traces),
    openTrace: (id) => ipcRenderer.invoke(PROFILER_IPC.openTrace, id),
    heapTake: (request) => ipcRenderer.invoke(PROFILER_IPC.heapTake, request),
    heapList: () => ipcRenderer.invoke(PROFILER_IPC.heapList),
    heapDiff: (request) => ipcRenderer.invoke(PROFILER_IPC.heapDiff, request),
    resolveSource: (request) => ipcRenderer.invoke(PROFILER_IPC.resolveSource, request),
    exportTrace: (request) => ipcRenderer.invoke(PROFILER_IPC.exportTrace, request)
  }
}
