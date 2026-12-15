import type {
  DebugControl,
  DebugEvent,
  EvalResult,
  ScopeInfo,
  SessionSnapshot,
  SourceBreakpoint,
  StackPage,
  VariablePage,
  ExceptionFilter
} from '../../shared/debug'

/** How to reach a debug adapter. stdio talks over the child's pipes, tcp connects to the port the child opens. */
export interface AdapterSpec {
  transport: 'stdio' | 'tcp'
  command: string
  args: string[]
  cwd?: string
  env?: Record<string, string>
  /** tcp: connect here once the child prints a matching line or the port opens. */
  host?: string
  port?: number
  /** tcp: the child chooses the port and prints it; this captures it from stdout (first group). */
  portFromOutput?: string
}

/** Everything the debug host needs to open one session. Built by the run service from a configuration and the toolchain. */
export interface DebugLaunchRequest {
  folder: string
  appId: string
  name: string
  adapter: AdapterSpec
  /** Which adapter family: picks small differences (js-debug child sessions, exception filter ids). */
  family: 'dotnet' | 'node' | 'python' | 'fake'
  request: 'launch' | 'attach'
  /** The body of the DAP launch or attach request. */
  args: Record<string, unknown>
  /** Absolute folder: stack frame paths inside it are reported repo-relative. */
  root: string
  breakpoints: Record<string, SourceBreakpoint[]>
  exceptions: ExceptionFilter[]
}

/** Main's side of the debug host: the run service calls it, the IPC layer forwards to it. */
export interface DebugSessions {
  start(request: DebugLaunchRequest): Promise<SessionSnapshot>
  control(sessionId: string, control: DebugControl): Promise<void>
  setBreakpoints(sessionId: string | null, folder: string, file: string, items: SourceBreakpoint[]): Promise<void>
  setExceptions(sessionId: string | null, filters: ExceptionFilter[], folder?: string): Promise<void>
  stack(sessionId: string, start: number): Promise<StackPage>
  scopes(sessionId: string, frameId: number): Promise<ScopeInfo[]>
  variables(sessionId: string, ref: number, start: number): Promise<VariablePage>
  evaluate(sessionId: string, frameId: number | null, expression: string, context: 'watch' | 'repl' | 'hover'): Promise<EvalResult>
  /** Session snapshots, output (as 'output' events with appId) and breakpoint verification arrive here. */
  onEvent(listener: (event: DebugEvent) => void): () => void
  dispose(): Promise<void>
}
