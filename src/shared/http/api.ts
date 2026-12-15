import type {
  ApprovalAnswer,
  CodeLanguage,
  Collection,
  CookieRow,
  EnvVariable,
  Environment,
  Folder,
  HistoryEntry,
  HttpApproval,
  HttpRequest,
  HttpSettings,
  ImportFormat,
  MockHit,
  MockServer,
  OpenTabs,
  RunConfig,
  RunRecord,
  RunProgress,
  SaveFileRequest,
  SendRequest,
  SendResult,
  StoredResponse,
  VariableInfo,
  Workspace,
} from './types'

export type Unsubscribe = () => void

export interface ImportResult {
  collections: number
  requests: number
  environments: number
  /** Secrets that were moved to the keychain, by variable name. */
  secretsMoved: string[]
  warnings: string[]
}

export interface WsEvent {
  connectionId: string
  kind: 'open' | 'message-in' | 'message-out' | 'error' | 'close'
  at: number
  text: string
}

/**
 * What the window can ask main for (exposed as `window.api.http`). Every call that takes `projectDir` works on that
 * project's `.dawsha/http`, or on the personal workspace when it is null.
 */
export interface HttpApi {
  load(projectDir: string | null): Promise<Workspace>

  saveCollection(projectDir: string | null, collection: Omit<Collection, 'dir' | 'requests' | 'folders'> & { folders?: Collection['folders'] }): Promise<Collection>
  deleteCollection(projectDir: string | null, collectionId: string): Promise<void>
  saveFolder(projectDir: string | null, collectionId: string, parentId: string | null, folder: Folder): Promise<void>
  deleteFolder(projectDir: string | null, collectionId: string, folderId: string): Promise<void>
  saveRequest(projectDir: string | null, collectionId: string, parentId: string | null, request: HttpRequest): Promise<void>
  deleteRequest(projectDir: string | null, collectionId: string, requestId: string): Promise<void>
  /** Moves a folder or request to a new parent (null = collection root) and index. */
  move(projectDir: string | null, collectionId: string, itemId: string, parentId: string | null, index: number): Promise<void>

  saveEnvironment(projectDir: string | null, environment: Environment): Promise<void>
  deleteEnvironment(projectDir: string | null, environmentId: string): Promise<void>
  saveGlobals(projectDir: string | null, globals: EnvVariable[]): Promise<void>
  setActiveEnvironment(projectDir: string | null, environmentId: string | null): Promise<void>
  /** The real value of one secret, only for the person pressing "Show". */
  revealSecret(projectDir: string | null, environmentId: string | 'globals', key: string): Promise<string>

  send(request: SendRequest): Promise<SendResult>
  cancel(projectDir: string | null, requestId: string): Promise<void>
  history(projectDir: string | null, filter?: { paneId?: string; text?: string; limit?: number }): Promise<HistoryEntry[]>
  /** The stored response of a history entry (masked, capped), or null when none was kept. */
  historyResponse(projectDir: string | null, historyId: string): Promise<StoredResponse | null>
  clearHistory(projectDir: string | null): Promise<void>
  cookies(projectDir: string | null): Promise<CookieRow[]>
  clearCookies(projectDir: string | null): Promise<void>
  /** What each `{{name}}` resolves to under the environment and collection. Secrets come back with `value: null`. */
  describeVariables(projectDir: string | null, collectionId: string | null, environmentId: string | null, names: string[]): Promise<VariableInfo[]>
  /** Runs the auth's token request and stores the token in its variable. */
  fetchOAuthToken(projectDir: string | null, collectionId: string | null, request: HttpRequest, environmentId: string | null): Promise<{ ok: boolean; message: string; expiresInSec?: number }>

  /** Parses a pasted curl into a request (the token, if any, moved into the auth as {{token}}). */
  parseCurl(text: string): Promise<{ ok: true; request: HttpRequest; movedToken: boolean } | { ok: false; error: string }>
  snippet(projectDir: string | null, request: HttpRequest, environmentId: string | null, language: CodeLanguage, includeSecrets: boolean): Promise<string>
  importFrom(projectDir: string | null, format: ImportFormat, source: { text: string } | { file: string }): Promise<ImportResult>
  exportCollection(projectDir: string | null, collectionId: string, file: string): Promise<void>
  /** Opens a native file picker; returns null when cancelled. */
  pickFile(purpose: 'import' | 'export' | 'body' | 'data'): Promise<string | null>
  /** Shows a native save dialog and writes there; resolves with the file name written, or null when cancelled. */
  saveFile(request: SaveFileRequest): Promise<string | null>
  /** Open request tabs of this workspace, kept on this machine. */
  loadTabs(projectDir: string | null): Promise<OpenTabs>
  saveTabs(projectDir: string | null, tabs: OpenTabs): Promise<void>

  startRun(config: RunConfig): Promise<string>
  stopRun(runId: string): Promise<void>
  /** Past runner runs of this workspace, newest first, kept on this machine. */
  listRuns(projectDir: string | null): Promise<RunRecord[]>
  getRun(projectDir: string | null, runId: string): Promise<RunRecord | null>
  onRunProgress(listener: (progress: RunProgress) => void): Unsubscribe

  mocks(projectDir: string | null): Promise<MockServer[]>
  saveMock(projectDir: string | null, mock: MockServer): Promise<MockServer>
  startMock(projectDir: string | null, mockId: string): Promise<MockServer>
  stopMock(projectDir: string | null, mockId: string): Promise<void>
  /** Stops the mock if it runs and forgets it. Creating one is `saveMock` with a new id. */
  deleteMock(projectDir: string | null, mockId: string): Promise<void>
  /** The last calls this mock answered, newest first (at most 200), kept in memory while the app runs. */
  mockLog(projectDir: string | null, mockId: string): Promise<MockHit[]>
  onMockHit(listener: (mockId: string, hit: MockHit) => void): Unsubscribe

  wsConnect(projectDir: string | null, request: HttpRequest, environmentId: string | null): Promise<string>
  wsSend(connectionId: string, text: string): Promise<void>
  wsClose(connectionId: string): Promise<void>
  onWsEvent(listener: (event: WsEvent) => void): Unsubscribe

  approvals(): Promise<HttpApproval[]>
  answerApproval(id: string, answer: ApprovalAnswer): Promise<void>
  onApproval(listener: (approvals: HttpApproval[]) => void): Unsubscribe
  /** Fires after any send (person or agent) so open history lists and the session side panel refresh. */
  onHistory(listener: (entry: HistoryEntry) => void): Unsubscribe
  /** Fires when files under .dawsha/http change outside Dawsha (git pull, an agent's edit). */
  onWorkspaceChanged(listener: (projectDir: string | null) => void): Unsubscribe

  settings(): Promise<HttpSettings>
  saveSettings(settings: HttpSettings): Promise<void>
}
