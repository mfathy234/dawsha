import type { DebugControl, DebugEvent, ExceptionFilter, SourceBreakpoint } from '../../shared/debug'
import type { DebugLaunchRequest } from './types'

/** Messages between main and the debug utility process. Main only validates and relays; the adapters live in the utility. */
export type HostRequest =
  | { id: number; op: 'start'; sessionId: string; request: DebugLaunchRequest }
  | { id: number; op: 'control'; sessionId: string; control: DebugControl }
  | { id: number; op: 'setBreakpoints'; sessionId: string | null; folder: string; file: string; items: SourceBreakpoint[] }
  | { id: number; op: 'setExceptions'; sessionId: string | null; filters: ExceptionFilter[] }
  | { id: number; op: 'stack'; sessionId: string; start: number }
  | { id: number; op: 'scopes'; sessionId: string; frameId: number }
  | { id: number; op: 'variables'; sessionId: string; ref: number; start: number }
  | { id: number; op: 'evaluate'; sessionId: string; frameId: number | null; expression: string; context: 'watch' | 'repl' | 'hover' }
  | { id: number; op: 'close'; sessionId: string }
  | { id: number; op: 'closeAll' }

export type HostReply = { id: number; ok: true; data: unknown } | { id: number; ok: false; error: string }
export type HostPush = { push: true; event: DebugEvent }
/** An adapter process the host started (or finished closing), so main can end a tree the host did not get to. */
export type HostAdapter = { adapter: true; pid: number; gone?: true }
export type HostMessage = HostReply | HostPush | HostAdapter

export const HOST_OPS = ['start', 'control', 'setBreakpoints', 'setExceptions', 'stack', 'scopes', 'variables', 'evaluate', 'close', 'closeAll'] as const
