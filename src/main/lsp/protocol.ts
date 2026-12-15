import type { LspContentChange, LspDiagnostic, LspLanguage, LspServerState } from '../../shared/lsp'

/** How to start one language server: main works this out; the host only launches it. */
export interface ServerSpec {
  /** Stable key for the server, such as "typescript:/work/app". One server per key. */
  id: string
  language: LspLanguage
  /** Shown to the user, such as "csharp-ls". */
  label: string
  command: string
  args: string[]
  cwd: string
  env?: Record<string, string>
  /** The workspace folder sent in `initialize`. */
  rootPath: string
  initializationOptions?: unknown
  /** The server reports its project load as progress: show Loading from the start until that progress ends, or briefly if none comes. */
  reportsLoad?: boolean
  /** The server ignores documents opened before its project load ended: open them again once it has. */
  reopenAfterLoad?: boolean
  /** Notifications sent right after `initialized`, for servers that need the solution named. */
  afterInitialize?: Array<{ method: string; params: unknown }>
}

/** Messages from main to the host. Ones with an id are answered with a HostReply. */
export type HostRequest =
  | { op: 'open'; id: number; spec: ServerSpec; uri: string; languageId: string; version: number; text: string }
  | { op: 'ensure'; id: number; spec: ServerSpec }
  | { op: 'change'; id: number; key: string; uri: string; version: number; changes: LspContentChange[] }
  | { op: 'close'; id: number; key: string; uri: string }
  | { op: 'request'; id: number; key: string; spec: ServerSpec; method: string; params: unknown; timeoutMs?: number; temp?: { uri: string; languageId: string; text: string } }
  | { op: 'cancel'; id: number; target: number }
  | { op: 'restart'; id: number; key: string; spec?: ServerSpec }
  | { op: 'stop'; id: number; key: string }
  | { op: 'shutdown'; id: number }

export type HostReply =
  | { id: number; ok: true; result: unknown; truncated?: boolean }
  | { id: number; ok: false; error: string; cancelled?: boolean }

/** Pushed by the host without a request. */
export type HostEvent =
  | { event: 'diagnostics'; key: string; uri: string; diagnostics: LspDiagnostic[] }
  | { event: 'state'; key: string; state: LspServerState; message?: string }
  | { event: 'quiet' }
  /** A language server process the host started, or one it has finished closing; main uses it to end a tree the host did not get to. */
  | { event: 'process'; pid: number; gone?: boolean }

export type HostMessage = HostReply | HostEvent

export const isHostEvent = (message: HostMessage): message is HostEvent => 'event' in message
