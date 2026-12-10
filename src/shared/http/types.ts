/**
 * The HTTP workspace contract: what is stored in `.dawsha/http`, what the window asks main for, and what agents
 * can do. Main owns sending, storage, secrets, scripts, the runner and mock servers; the window only renders.
 */

export type HttpMethod = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD' | 'OPTIONS'
export type RequestKind = 'http' | 'graphql' | 'websocket'
export const HTTP_METHODS: readonly HttpMethod[] = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS']
/** Methods an agent may send without asking, when access is 'ask-writes'. */
export const SAFE_METHODS: readonly HttpMethod[] = ['GET', 'HEAD', 'OPTIONS']

export interface KeyValue {
  key: string
  value: string
  enabled: boolean
  description?: string
}

export interface FormField extends KeyValue {
  /** 'file' sends the file at `value` (an absolute path, or one relative to the project folder). */
  type: 'text' | 'file'
}

export type RawLanguage = 'json' | 'text' | 'xml' | 'html' | 'javascript'

export type RequestBody =
  | { type: 'none' }
  | { type: 'raw'; language: RawLanguage; text: string }
  | { type: 'urlencoded'; fields: KeyValue[] }
  | { type: 'form'; fields: FormField[] }
  | { type: 'binary'; file: string }
  | { type: 'graphql'; query: string; variables: string }

export type AuthType = 'inherit' | 'none' | 'bearer' | 'basic' | 'apikey' | 'oauth2' | 'digest' | 'aws' | 'ntlm'

export type Auth =
  | { type: 'inherit' }
  | { type: 'none' }
  | { type: 'bearer'; token: string }
  | { type: 'basic'; username: string; password: string }
  | { type: 'apikey'; key: string; value: string; addTo: 'header' | 'query' }
  | {
      type: 'oauth2'
      grant: 'client_credentials' | 'password' | 'authorization_code' | 'refresh_token'
      tokenUrl: string
      authUrl?: string
      clientId: string
      clientSecret?: string
      username?: string
      password?: string
      scope?: string
      /** The variable the fetched access token is stored in, a secret of the active environment. */
      tokenVariable: string
    }
  | { type: 'digest'; username: string; password: string }
  | { type: 'aws'; accessKey: string; secretKey: string; region: string; service: string; sessionToken?: string }
  | { type: 'ntlm'; username: string; password: string; domain?: string }

export interface RequestSettings {
  verifySsl: 'auto' | 'on' | 'off' // auto: off for localhost/127.0.0.1/::1, on elsewhere
  followRedirects: boolean
  maxRedirects: number
  timeoutMs: number
  useCookieJar: boolean
  encodeUrl: boolean
  useSystemProxy: boolean
}

export const DEFAULT_SETTINGS: RequestSettings = {
  verifySsl: 'auto', followRedirects: true, maxRedirects: 10, timeoutMs: 30_000, useCookieJar: true, encodeUrl: true, useSystemProxy: false,
}

export interface Scripts {
  preRequest: string
  postResponse: string
}

export interface SavedExample {
  id: string
  name: string
  status: number
  headers: KeyValue[]
  body: string
  /** Mock matching: optional rules the request must meet for this example to be served. */
  match?: { header?: KeyValue; query?: KeyValue; bodyContains?: string }
}

export interface HttpRequest {
  id: string
  name: string
  kind: RequestKind
  method: HttpMethod
  /** May contain {{variables}} and :pathVariables. */
  url: string
  params: KeyValue[]
  pathVariables: KeyValue[]
  headers: KeyValue[]
  body: RequestBody
  auth: Auth
  scripts: Scripts
  settings: Partial<RequestSettings>
  examples: SavedExample[]
  docs?: string
}

export interface Folder {
  id: string
  name: string
  auth: Auth
  scripts: Scripts
  /** Child folder ids and request ids, in order. */
  order: string[]
}

export interface Collection {
  id: string
  name: string
  /** The folder holding it: `<project>/.dawsha/http/<slug>/`. */
  dir: string
  auth: Auth
  scripts: Scripts
  variables: KeyValue[]
  docs?: string
  /** Top-level folder ids and request ids, in order. */
  order: string[]
  folders: Record<string, Folder>
  requests: Record<string, HttpRequest>
}

export type VariableType = 'default' | 'secret'

export interface EnvVariable {
  key: string
  type: VariableType
  /** Written to the file and shared through git. Always '' for a secret. */
  sharedValue: string
  /** Kept on this machine only (app data; secrets encrypted with safeStorage). Masked as '' when sent to the window unless revealed. */
  currentValue: string
  enabled: boolean
}

export interface Environment {
  id: string
  name: string
  variables: EnvVariable[]
}

export interface Workspace {
  /** The project folder the collections belong to, or null for the personal scratch workspace in app data. */
  projectDir: string | null
  collections: Collection[]
  environments: Environment[]
  globals: EnvVariable[]
  activeEnvironmentId: string | null
}

/* ---------- Sending ---------- */

export interface Timing {
  socketMs: number
  dnsMs: number
  tcpMs: number
  tlsMs: number
  ttfbMs: number
  downloadMs: number
  totalMs: number
}

export interface TestResult {
  name: string
  passed: boolean
  error?: string
}

export interface CookieRow {
  name: string
  value: string
  domain: string
  path: string
  expires: string | null
  httpOnly: boolean
  secure: boolean
}

export interface ScriptLog {
  level: 'log' | 'info' | 'warn' | 'error'
  text: string
  phase: 'pre' | 'post'
}

export interface HttpResponse {
  status: number
  statusText: string
  httpVersion: string
  headers: KeyValue[]
  /** The body as text (UTF-8) when it is text and under the cap; otherwise null and `bodyFile` holds it. */
  bodyText: string | null
  bodyFile: string | null
  bodyBytes: number
  contentType: string
  timing: Timing
  cookies: CookieRow[]
  tests: TestResult[]
  logs: ScriptLog[]
  /** The request as it went out, variables resolved and secrets masked: for the console and Copy as curl. */
  sent: { method: string; url: string; headers: KeyValue[]; bodyPreview: string }
}

export type SendFailureCode = 'connection_refused' | 'dns' | 'tls' | 'timeout' | 'cancelled' | 'too_large' | 'script_error' | 'bad_request' | 'denied' | 'other'

export type SendResult =
  | { ok: true; response: HttpResponse }
  | { ok: false; code: SendFailureCode; message: string; logs: ScriptLog[] }

export type Caller = { kind: 'user'; paneId?: string } | { kind: 'agent'; paneId: string; agent: string; title: string }

export interface SendRequest {
  projectDir: string | null
  /** A saved request, or an unsaved one from an open tab. */
  request: HttpRequest
  collectionId: string | null
  environmentId: string | null
  /** Extra variables for this send only (agent overrides, runner data rows). */
  variables?: Record<string, string>
  caller: Caller
  /** False keeps the call in history without its response body (the runner's "Save responses" off). */
  keepResponse?: boolean
}

export interface HistoryEntry {
  id: string
  at: number
  method: string
  url: string
  status: number | null
  totalMs: number | null
  caller: Caller
  /** Set when the call came from a session, so the session's HTTP side panel can list it. */
  paneId: string | null
  requestId: string | null
  collectionId: string | null
  /** Size of the response body, when a response arrived. */
  bodyBytes?: number | null
  /** Set when the call was one step of a runner run. */
  runId?: string | null
}

/** The response of a past call, kept with its history entry (masked and capped) so a list can show it later. */
export interface StoredResponse {
  status: number
  statusText: string
  contentType: string
  headers: KeyValue[]
  bodyText: string | null
  bodyBytes: number
  /** True when `bodyText` was cut at the stored-body cap. */
  truncated: boolean
  httpVersion?: string
  timing?: Timing
  tests?: TestResult[]
  logs?: ScriptLog[]
  /** The request as it went out (masked). */
  sent?: HttpResponse['sent']
}

/** Characters of a body kept with a history entry, whatever the body cap setting allows. */
export const STORED_BODY_CAP = 1_000_000

export type VariableSource = 'environment' | 'collection' | 'globals' | 'built-in' | 'unset'

/** What a `{{name}}` resolves to. A secret's value never leaves main: `value` is null and `secret` is true. */
export interface VariableInfo {
  name: string
  value: string | null
  secret: boolean
  source: VariableSource
}

/** A finished (or stopped) runner run, kept on this machine with its result table. */
export interface RunRecord {
  runId: string
  at: number
  collectionId: string
  collectionName: string
  folderName: string | null
  environmentName: string | null
  caller: Caller
  iterations: number
  progress: RunProgress
}

/** One request tab as the window holds it, saved per workspace on this machine. */
export interface SavedTab {
  id: string
  draft: HttpRequest
  baseline: HttpRequest | null
  collectionId: string | null
  parentId: string | null
}

export interface OpenTabs {
  tabs: SavedTab[]
  activeId: string | null
}

export type SaveFilePurpose = 'response-body' | 'run-results'

/** Main shows the save dialog and writes; the window never chooses or sees a path. */
export interface SaveFileRequest {
  purpose: SaveFilePurpose
  suggestedName: string
  source: { text: string } | { bodyFile: string }
}

/* ---------- Agents ---------- */

export type AgentAccess = 'off' | 'ask-writes' | 'ask-all' | 'never-ask'

export interface HttpSettings {
  agentAccess: AgentAccess
  /** Environment ids where writes from agents never ask. */
  trustedWriteEnvironments: string[]
  historyLimit: number
  bodyCapBytes: number
}

export const HTTP_HISTORY_LIMIT_MAX = 5000
export const HTTP_BODY_CAP_MAX_BYTES = 100 * 1024 * 1024
export const DEFAULT_HTTP_SETTINGS: HttpSettings = { agentAccess: 'ask-writes', trustedWriteEnvironments: [], historyLimit: 500, bodyCapBytes: 10 * 1024 * 1024 }

/** An agent's request waiting for the person, shown as the approval card in the session's HTTP side panel. */
export interface HttpApproval {
  id: string
  caller: Extract<Caller, { kind: 'agent' }>
  environmentName: string
  method: string
  url: string
  bodyPreview: string
  requestName: string | null
}

export type ApprovalAnswer = 'allow' | 'deny' | 'always-env'

/* ---------- Runner and mocks ---------- */

export interface RunConfig {
  projectDir: string | null
  collectionId: string
  /** A folder id, or null for the whole collection. */
  folderId: string | null
  /** Request ids to run, in order (unticked ones left out). */
  requestIds: string[]
  environmentId: string | null
  iterations: number
  delayMs: number
  /** Absolute path of a CSV or JSON data file; each row is one iteration's variables. */
  dataFile: string | null
  stopOnFailure: boolean
  keepVariables: boolean
  /** Keep each call's response with its history entry. Defaults to true. */
  saveResponses?: boolean
}

export interface RunStep {
  iteration: number
  requestId: string
  name: string
  method: string
  status: number | null
  totalMs: number | null
  tests: TestResult[]
  error?: string
}

export const RUN_MAX_ITERATIONS = 10_000
export const RUN_MAX_STORED_STEPS = 500

export interface RunProgress {
  runId: string
  done: boolean
  total: number
  /** The steps stored for the run; on a `delta` event only the steps finished since the previous event. */
  steps: RunStep[]
  /** Steps finished so far, including any beyond the stored cap. */
  completed?: number
  passed?: number
  failed?: number
  delta?: boolean
}

export interface MockServer {
  id: string
  name: string
  collectionId: string
  port: number
  delayMs: number
  running: boolean
}

export interface MockHit {
  at: number
  method: string
  path: string
  status: number
  exampleName: string | null
}

/* ---------- Import / export ---------- */

export type ImportFormat = 'postman-collection' | 'postman-environment' | 'postman-dump' | 'curl' | 'openapi' | 'dothttp' | 'insomnia' | 'bruno' | 'har'
export type CodeLanguage = 'curl' | 'fetch' | 'csharp' | 'python' | 'http'
