import type { FlameData } from './speedscope'
import type { CounterSample } from './dotnetCounters'
import type { HeapDiff } from './gcdumpReport'

export const PROFILER_IPC = {
  status: 'profiler:status',
  install: 'profiler:install',
  processes: 'profiler:processes',
  countersStart: 'profiler:counters-start',
  countersRead: 'profiler:counters-read',
  countersStop: 'profiler:counters-stop',
  recordStart: 'profiler:record-start',
  recordStop: 'profiler:record-stop',
  recordCancel: 'profiler:record-cancel',
  traces: 'profiler:traces',
  openTrace: 'profiler:open-trace',
  heapTake: 'profiler:heap-take',
  heapList: 'profiler:heap-list',
  heapDiff: 'profiler:heap-diff',
  resolveSource: 'profiler:resolve-source',
  exportTrace: 'profiler:export-trace'
} as const satisfies Record<string, `profiler:${string}`>

export type ProfilerToolName = 'dotnet-trace' | 'dotnet-counters' | 'dotnet-gcdump'
export const PROFILER_TOOLS: readonly ProfilerToolName[] = ['dotnet-trace', 'dotnet-counters', 'dotnet-gcdump']

export interface ProfilerStatus {
  dotnet: boolean
  tools: Record<ProfilerToolName, boolean>
  /** A recording is running now (it survives the panel being hidden). */
  recording: { pid: number; startedAt: number; name: string } | null
}

export interface ProfilerProcess {
  pid: number
  name: string
  command: string
  /** The run bar entry that started it, when there is one. */
  run?: string
  port?: number
}

export type ProfilerResult<T extends object = object> = ({ ok: true } & T) | { ok: false; error: string }

export interface TraceInfo {
  id: string
  label: string
  at: number
  bytes: number
  durationMs?: number
  samples?: number
}

export interface HeapInfo {
  id: string
  label: string
  at: number
  pid: number
  /** Heap size in MB from the report. */
  megabytes: number
}

export interface CounterRead {
  running: boolean
  samples: CounterSample[]
  error?: string
}

export type OpenTrace = ProfilerResult<{ trace: TraceInfo; flame: FlameData }>

export interface SourceSpot {
  path: string
  line: number
}

export interface ProfilerApi {
  status(): Promise<ProfilerStatus>
  install(tool: ProfilerToolName): Promise<ProfilerResult>
  processes(folder: string): Promise<ProfilerResult<{ processes: ProfilerProcess[] }>>
  countersStart(pid: number): Promise<ProfilerResult>
  countersRead(afterSeq: number): Promise<CounterRead>
  countersStop(): Promise<void>
  recordStart(request: { folder: string; pid: number; name: string }): Promise<ProfilerResult>
  recordStop(): Promise<OpenTrace>
  recordCancel(): Promise<void>
  traces(): Promise<TraceInfo[]>
  openTrace(id: string): Promise<OpenTrace>
  heapTake(request: { pid: number; name: string }): Promise<ProfilerResult<{ snapshot: HeapInfo }>>
  heapList(): Promise<HeapInfo[]>
  heapDiff(request: { before: string; after: string }): Promise<ProfilerResult<{ diff: HeapDiff }>>
  resolveSource(request: { folder: string; frame: string }): Promise<SourceSpot | null>
  /** Asks where to save, then main writes the file itself. `cancelled` when the person closes the dialog. */
  exportTrace(request: { id: string; what: 'trace' | 'hot' }): Promise<ProfilerResult<{ path: string }> | { ok: false; cancelled: true; error: string }>
}
