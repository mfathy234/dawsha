/** What the Run bar, the Run & Debug view and main agree on. Paths are repo-relative with forward slashes unless a field says otherwise. */

export const DEBUG_LIMITS = {
  framesPerPage: 20,
  variablesPerPage: 100,
  valueBytes: 4096,
  outputBatchMs: 50,
  outputKeepBytes: 400_000,
  messageBytes: 256 * 1024,
  maxRunning: 8
} as const

export type RunMode = 'run' | 'debug' | 'hot'
export type ConfigKind = 'net' | 'node' | 'python' | 'docker' | 'custom'

export interface RunConfig {
  /** Stable across scans: `<source>#<name>`. */
  id: string
  name: string
  /** The app it starts, shown while it runs. */
  app: string
  /** Group heading in the dropdown, e.g. ".NET: launchSettings.json". */
  group: string
  /** Short form shown on the right of the dropdown button, e.g. ".NET profile". */
  groupShort: string
  kind: ConfigKind
  /** File the configuration came from. */
  source: string
  /** Working folder. */
  cwd: string
  /** The address it listens on, when known. */
  url?: string
  canDebug: boolean
  canHot: boolean
  /** Saved in .dawsha/run.json (or an override of a detected one). */
  custom: boolean
  /** The file and line that start it (Main, top-level statements, the main script): the gutter run-entry. */
  entry?: { path: string; line: number }
  command: string
  args: string
  env: Record<string, string>
}

export interface RunConfigList {
  configs: RunConfig[]
  warnings: string[]
  /** The last configuration chosen in this checkout. */
  selected: string | null
}

export interface CustomConfigInput {
  /** Set when editing; a detected id saves an override. */
  id?: string
  name: string
  command: string
  args: string
  cwd: string
  env: Record<string, string>
  url?: string
}

export type AppStatus = 'building' | 'starting' | 'running' | 'stopping' | 'exited' | 'failed'

export interface RunApp {
  id: string
  configId: string
  folder: string
  name: string
  kind: ConfigKind
  mode: RunMode
  status: AppStatus
  url?: string
  startedAt: number
  pid?: number
  sessionId?: string
  exitCode?: number | null
  /** A debug session has unapplied source edits. */
  restartNeeded?: boolean
}

export interface BuildProblem {
  file: string
  line: number
  column: number
  severity: 'error' | 'warning'
  code: string
  message: string
}

export type ToolchainId = 'sharpdbg' | 'netcoredbg' | 'js-debug' | 'debugpy'

export interface ToolchainStatus {
  id: ToolchainId
  label: string
  version: string
  sizeBytes: number
  installed: boolean
  platformSupported: boolean
  note?: string
}

export interface PortOwner {
  pid: number
  name: string
  startedAt?: string
}

export type RunOutcome =
  | { ok: true; app: RunApp }
  | { ok: false; kind: 'port-in-use'; configId: string; port: number; owner: PortOwner | null }
  | { ok: false; kind: 'build-failed'; appId: string; problems: BuildProblem[] }
  | { ok: false; kind: 'debugger-missing'; toolchain: ToolchainStatus }
  | { ok: false; kind: 'needs-trust'; configId: string; name: string; command: string; args: string; cwd: string; env: Record<string, string>; reason: 'new' | 'changed'; hash: string }
  | { ok: false; kind: 'error'; message: string }

export interface DebugTestTarget {
  framework: 'vitest' | 'jest'
  /** Project-relative path of the test file. */
  file: string
  /** The test's own name, used as the runner's name filter. */
  name: string
}

export interface RunOptions {
  /** Debug one test of a JavaScript test file instead of a run configuration. */
  test?: DebugTestTarget
  /** Start on this port instead of the configured one ("Use port N+1"). */
  port?: number
}

export interface SourceBreakpoint {
  line: number
  enabled: boolean
  condition?: string
  hitCondition?: string
  logMessage?: string
}

export interface ExceptionFilter {
  id: string
  label: string
  enabled: boolean
}

export interface SavedBreakpoints {
  files: Record<string, SourceBreakpoint[]>
  exceptions: ExceptionFilter[]
}

export interface StackFrameInfo {
  id: number
  name: string
  /** Repo-relative when inside the checkout, else absolute; null when the adapter has no source. */
  file: string | null
  line: number
  column: number
  external?: boolean
}

export interface ScopeInfo {
  name: string
  ref: number
  expensive: boolean
}

export interface VariableInfo {
  name: string
  value: string
  type?: string
  /** Non-zero when it can be expanded. */
  ref: number
  /** The value was cut at 4 KB. */
  truncated?: boolean
}

export interface VariablePage {
  items: VariableInfo[]
  hasMore: boolean
}

export interface StackPage {
  frames: StackFrameInfo[]
  total: number
}

export interface EvalResult {
  value: string
  type?: string
  ref: number
  truncated?: boolean
  error?: string
}

export type DebugSessionState = 'starting' | 'running' | 'paused' | 'ended'

export interface SessionSnapshot {
  id: string
  appId: string
  folder: string
  name: string
  state: DebugSessionState
  threadId?: number
  /** breakpoint, step, exception, pause, entry */
  reason?: string
  top?: StackFrameInfo | null
  /** The exception text when it stopped on one. */
  description?: string
}

export type DebugControl = 'continue' | 'pause' | 'stepOver' | 'stepInto' | 'stepOut' | 'restart' | 'stop'

export type OutputCategory = 'stdout' | 'stderr' | 'console' | 'important'

export interface HotReloadEvent {
  appId: string
  outcome: 'applied' | 'cannot-apply' | 'building'
  message: string
  file?: string
  ms?: number
}

export type DebugEvent =
  | { type: 'apps'; apps: RunApp[] }
  | { type: 'output'; appId: string; text: string; category: OutputCategory; seq: number }
  | { type: 'session'; session: SessionSnapshot }
  | { type: 'breakpoints'; folder: string; file: string; items: Array<{ line: number; verified: boolean; message?: string }> }
  | { type: 'hot'; hot: HotReloadEvent }
  | { type: 'build'; appId: string; problems: BuildProblem[] }
  | { type: 'toolchain'; id: ToolchainId; state: 'downloading' | 'verifying' | 'installed' | 'failed'; percent: number; message?: string }

/** Run-bar and debug-view settings that the user changes and main must honour. */
export const DEFAULT_EXCEPTION_FILTERS: ExceptionFilter[] = [
  { id: 'all', label: 'All exceptions', enabled: false },
  { id: 'uncaught', label: 'Uncaught exceptions', enabled: true }
]
