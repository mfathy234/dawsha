import type {
  LspChangeRequest, LspCloseRequest, LspDiagnosticsEvent, LspLanguage, LspOpenRequest, LspReply, LspRequest, LspState, LspStateEvent
} from './lsp'

export const LSP_IPC = {
  open: 'lsp:open',
  change: 'lsp:change',
  close: 'lsp:close',
  request: 'lsp:request',
  cancel: 'lsp:cancel',
  state: 'lsp:state',
  restart: 'lsp:restart',
  install: 'lsp:install',
  diagnostics: 'lsp:diagnostics',
  stateChanged: 'lsp:state-changed'
} as const satisfies Record<string, `lsp:${string}`>

export interface LspApi {
  /** Opens a document in its language server; the text crosses IPC once, here. Starts the server on first use. */
  open(request: LspOpenRequest): Promise<LspState | null>
  /** Incremental edits for an open document. Fire and forget; ordered with the other calls. */
  change(request: LspChangeRequest): void
  close(request: LspCloseRequest): void
  request(request: LspRequest): Promise<LspReply>
  cancel(requestId: number): void
  /** The server state for a file's language, without starting anything. */
  state(folder: string, path: string): Promise<LspState | null>
  restart(folder: string, path: string): Promise<LspState | null>
  /** Installs csharp-ls with the dotnet SDK, then lets the next open start it. */
  install(): Promise<{ ok: true } | { ok: false; error: string }>
  onDiagnostics(listener: (event: LspDiagnosticsEvent) => void): () => void
  onState(listener: (event: LspStateEvent) => void): () => void
}

export type { LspLanguage }
