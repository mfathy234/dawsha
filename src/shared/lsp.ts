// The contract between the Files editor (renderer), main and the language host. Positions are LSP positions: 0-based lines and UTF-16 characters.

export type LspLanguage = 'typescript' | 'csharp' | 'python'

export type LspServerState = 'idle' | 'starting' | 'loading' | 'ready' | 'missing' | 'stopped' | 'error'

export interface LspPosition { line: number; character: number }
export interface LspRange { start: LspPosition; end: LspPosition }

export interface LspState {
  language: LspLanguage
  state: LspServerState
  /** The server that answers, such as "csharp-ls" or "typescript-language-server". Absent while none is found. */
  server?: string
  /** One line for the status bar: what is loading, or why the server stopped. */
  message?: string
  /** True when the server can be installed on a click (csharp-ls with a dotnet SDK present). */
  canInstall?: boolean
}

export interface LspStateEvent extends LspState { folder: string }

export interface LspContentChange {
  /** Absent for a full replacement; the full text only crosses IPC when a document opens. */
  range?: LspRange
  rangeLength?: number
  text: string
}

export interface LspDiagnostic {
  range: LspRange
  /** 1 error, 2 warning, 3 information, 4 hint. */
  severity?: 1 | 2 | 3 | 4
  code?: string | number
  source?: string
  message: string
  tags?: number[]
}

export interface LspDiagnosticsEvent {
  folder: string
  /** Project-relative path with forward slashes. */
  path: string
  diagnostics: LspDiagnostic[]
}

export interface LspOpenRequest {
  folder: string
  /** Project-relative path with forward slashes. */
  path: string
  version: number
  text: string
}

export interface LspChangeRequest {
  folder: string
  path: string
  version: number
  changes: LspContentChange[]
}

export interface LspCloseRequest { folder: string; path: string }

export interface LspRequest {
  folder: string
  /** The document the request is about; it anchors the server for workspace-wide requests too. */
  path: string
  /** One of LSP_REQUEST_METHODS. */
  method: string
  /** The LSP params without `textDocument`: main adds the document's URI. Resolve requests carry the item itself. */
  params: unknown
  /** Chosen by the caller so it can cancel the request. */
  requestId: number
}

export type LspReply =
  | { ok: true; result: unknown; truncated?: boolean }
  | { ok: false; error: string; cancelled?: boolean }

export const LSP_REQUEST_METHODS = [
  'textDocument/completion', 'completionItem/resolve', 'textDocument/hover', 'textDocument/signatureHelp',
  'textDocument/definition', 'textDocument/typeDefinition', 'textDocument/implementation', 'textDocument/references',
  'textDocument/documentHighlight', 'textDocument/documentSymbol', 'textDocument/prepareRename', 'textDocument/rename',
  'textDocument/codeAction', 'codeAction/resolve', 'textDocument/formatting', 'textDocument/rangeFormatting',
  'textDocument/semanticTokens/full', 'textDocument/semanticTokens/range', 'textDocument/foldingRange',
  'textDocument/prepareCallHierarchy', 'callHierarchy/incomingCalls', 'callHierarchy/outgoingCalls',
  'workspace/symbol', 'workspace/executeCommand'
] as const
export type LspRequestMethod = (typeof LSP_REQUEST_METHODS)[number]

/** Limits that keep one reply small enough to cross IPC. */
export const LSP_MAX_COMPLETION_ITEMS = 200
export const LSP_MAX_MESSAGE_BYTES = 256 * 1024
export const LSP_IDLE_MS = 10 * 60_000
export const LSP_MAX_HEAVY_SERVERS = 2

const LANGUAGE_BY_EXTENSION: Record<string, LspLanguage> = {
  ts: 'typescript', tsx: 'typescript', mts: 'typescript', cts: 'typescript', js: 'typescript', jsx: 'typescript', mjs: 'typescript', cjs: 'typescript',
  cs: 'csharp', csx: 'csharp',
  py: 'python', pyi: 'python'
}

const LANGUAGE_ID_BY_EXTENSION: Record<string, string> = {
  ts: 'typescript', tsx: 'typescriptreact', mts: 'typescript', cts: 'typescript', js: 'javascript', jsx: 'javascriptreact', mjs: 'javascript', cjs: 'javascript',
  cs: 'csharp', csx: 'csharp', py: 'python', pyi: 'python'
}

const extensionOf = (path: string): string => /\.([^./\\]+)$/.exec(path)?.[1]?.toLowerCase() ?? ''

/** The language server family that serves a file, or null when none does. */
export const lspLanguageFor = (path: string): LspLanguage | null => LANGUAGE_BY_EXTENSION[extensionOf(path)] ?? null
/** The LSP languageId sent with didOpen. */
export const lspLanguageIdFor = (path: string): string => LANGUAGE_ID_BY_EXTENSION[extensionOf(path)] ?? 'plaintext'
