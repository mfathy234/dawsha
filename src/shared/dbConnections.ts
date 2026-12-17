/** Database connections for the Services area: field rules, connection-string parsing and statement checks. Pure, so main and the dialog share it. */

export const DB_ENGINES = ['postgres', 'sqlserver', 'mysql', 'sqlite', 'mongodb'] as const
export type DbEngine = typeof DB_ENGINES[number]
export type DbAuth = 'password' | 'windows'
export type DbMode = 'details' | 'string'

export const ENGINE_LABELS: Record<DbEngine, string> = {
  postgres: 'PostgreSQL', sqlserver: 'SQL Server', mysql: 'MySQL', sqlite: 'SQLite', mongodb: 'MongoDB'
}
export const DEFAULT_PORTS: Record<DbEngine, number> = { postgres: 5432, sqlserver: 1433, mysql: 3306, sqlite: 0, mongodb: 27017 }
export const AUTH_LABELS: Record<DbAuth, string> = { password: 'Username & password', windows: 'Windows authentication' }
export const CONNECTION_STRING_EXAMPLES: Record<DbEngine, string> = {
  postgres: 'postgresql://localhost:5432/store',
  sqlserver: 'Server=localhost,1433;Database=store;Trusted_Connection=True;',
  mysql: 'mysql://localhost:3306/store',
  sqlite: 'Data Source=C:\\Data\\store.db',
  mongodb: 'mongodb://localhost:27017/store'
}

export const MAX_RESULT_ROWS = 1000
export const MAX_NODE_ITEMS = 500
export const MAX_CELL_CHARS = 4096
export const MAX_PAYLOAD_CHARS = 5 * 1024 * 1024
export const PREVIEW_ROWS = 50
/** Rows a table tab loads; the grid only builds the ones on screen. */
export const BROWSE_ROWS = 500
export const QUERY_TIMEOUT_MS = 30_000
export const MAX_SQL_LENGTH = 200_000
export const MAX_CONNECTIONS = 50
export const MAX_NAME_LENGTH = 44

export interface DbConnectionInput {
  id?: string
  name: string
  engine: DbEngine
  mode: DbMode
  host: string
  port: number
  database: string
  file: string
  auth: DbAuth
  user: string
  password: string
  connectionString: string
  ssl: boolean
  readOnly: boolean
}

/** What the renderer may see of a saved connection: never a password or a connection string. */
export interface DbConnectionInfo {
  id: string
  name: string
  engine: DbEngine
  mode: DbMode
  host: string
  port: number
  database: string
  file: string
  auth: DbAuth
  user: string
  ssl: boolean
  readOnly: boolean
  address: string
}

export type DbCell = string | number | boolean | null
/** Where a result's columns came from, when the driver can prove every one belongs to a single table. */
export interface DbOrigin { schema: string; table: string; columns: (string | null)[] }
export interface DbQueryResult {
  columns: string[]
  rows: DbCell[][]
  rowCount: number
  truncated: boolean
  ms: number
  affected?: number
  origin?: DbOrigin
}
export interface DbTable { name: string; kind: 'table' | 'view' | 'collection' }
/** One level of the explorer. `more` is true when the node held more than the cap and the filter box should narrow it. */
export interface DbTableList { tables: DbTable[]; more: boolean }
export interface DbColumn { name: string; type: string; nullable: boolean; primary: boolean }
/** `code` lets the view react to a refusal: a read-only connection, or a write that still needs its confirm. */
export type DbOutcome<T> = ({ ok: true } & T) | { ok: false; error: string; code?: 'read-only' | 'confirm' }

export interface DbCandidate {
  engine: DbEngine
  host: string
  port: number
  name: string
  source: 'local' | 'docker'
}

const HOST = /^[\w.:\-[\]]{1,253}$/
const DATABASE = /^[\w .$@#:\-]{1,128}$/
const ID = /^[0-9a-f-]{8,64}$/i

export const isDbId = (value: unknown): value is string => typeof value === 'string' && ID.test(value)
export const isDbEngine = (value: unknown): value is DbEngine => typeof value === 'string' && (DB_ENGINES as readonly string[]).includes(value)
export const isAbsoluteFile = (value: string): boolean => /^(?:[A-Za-z]:[\\/]|\\\\|\/)/.test(value) && !value.includes('\0') && value.length <= 1024

export const connectionAddress = (c: Pick<DbConnectionInfo, 'engine' | 'host' | 'port' | 'file'>): string =>
  c.engine === 'sqlite' ? c.file : `${c.host}:${c.port}`

export interface ParsedString {
  host: string
  port: number
  database: string
  user: string
  password: string
  ssl: boolean
  file: string
  auth: DbAuth
}

const blank = (): ParsedString => ({ host: '', port: 0, database: '', user: '', password: '', ssl: false, file: '', auth: 'password' })
const decode = (text: string): string => { try { return decodeURIComponent(text) } catch { return text } }
const truthy = (value: string | undefined): boolean => /^(?:true|yes|1|require|required|verify-ca|verify-full|verify_ca|verify_identity|sspi)$/i.test(value ?? '')
const URL_FORM = /^([a-z][a-z0-9+.-]*):\/\/(?:([^:@/?]*)(?::([^@/?]*))?@)?([^/?#]*)(?:\/([^?#]*))?(?:\?([^#]*))?$/i
const URL_SCHEMES: Record<Exclude<DbEngine, 'sqlite'>, string[]> = {
  postgres: ['postgres', 'postgresql'], sqlserver: ['sqlserver', 'mssql'], mysql: ['mysql'], mongodb: ['mongodb', 'mongodb+srv']
}

function splitHostPort(text: string, separator: ':' | ','): { host: string; port: string } {
  const bracket = /^\[([^\]]+)\](?::(\d+))?$/.exec(text)
  if (bracket) return { host: bracket[1], port: bracket[2] ?? '' }
  const at = text.lastIndexOf(separator)
  return at > 0 && /^\d+$/.test(text.slice(at + 1)) && (separator === ',' || text.indexOf(':') === at)
    ? { host: text.slice(0, at), port: text.slice(at + 1) } : { host: text, port: '' }
}

function parseUrl(engine: Exclude<DbEngine, 'sqlite'>, raw: string): ParsedString {
  const match = URL_FORM.exec(raw)
  if (!match || !URL_SCHEMES[engine].includes(match[1].toLowerCase())) {
    throw new Error(`This is not a ${ENGINE_LABELS[engine]} connection string. Use a form like ${CONNECTION_STRING_EXAMPLES[engine]}.`)
  }
  const out = blank()
  out.user = decode(match[2] ?? '')
  out.password = decode(match[3] ?? '')
  const hosts = match[4].split(',')[0]
  const { host, port } = splitHostPort(hosts, ':')
  out.host = decode(host)
  out.port = port ? Number(port) : 0
  out.database = decode(match[5] ?? '')
  const query = new URLSearchParams(match[6] ?? '')
  for (const key of ['sslmode', 'ssl', 'tls', 'ssl-mode', 'encrypt']) if (truthy(query.get(key) ?? undefined)) out.ssl = true
  if (match[1].toLowerCase() === 'mongodb+srv') out.ssl = true
  if (!out.database && query.get('database')) out.database = query.get('database') ?? ''
  return out
}

function parsePairs(raw: string): ParsedString {
  const fields = new Map<string, string>()
  for (const part of raw.split(';')) {
    const at = part.indexOf('=')
    if (at > 0) fields.set(part.slice(0, at).trim().toLowerCase(), part.slice(at + 1).trim())
  }
  const get = (...keys: string[]) => keys.map((key) => fields.get(key)).find((value) => value !== undefined) ?? ''
  const out = blank()
  const server = get('server', 'data source', 'host', 'address', 'addr', 'network address').replace(/^(?:tcp|np):/i, '')
  const split = splitHostPort(server, server.includes(',') ? ',' : ':')
  out.host = split.host
  out.port = Number(get('port') || split.port || 0)
  out.database = get('database', 'initial catalog')
  out.user = get('user id', 'uid', 'user', 'username')
  out.password = get('password', 'pwd')
  out.ssl = truthy(get('encrypt', 'ssl mode', 'sslmode', 'ssl'))
  if (truthy(get('trusted_connection', 'integrated security'))) out.auth = 'windows'
  return out
}

/** Turns a pasted connection string into fields. Throws a message fit to show the user. */
export function parseConnectionString(engine: DbEngine, input: string): ParsedString {
  const raw = input.trim()
  if (!raw) throw new Error('Paste a connection string.')
  if (engine === 'sqlite') {
    const out = blank()
    const file = raw.replace(/^sqlite:\/\/\//i, '').replace(/^data source\s*=\s*/i, '').split(';')[0].trim()
    if (!file) throw new Error('Add the path of the database file.')
    out.file = file
    return out
  }
  const parsed = raw.includes('://') ? parseUrl(engine, raw) : parsePairs(raw)
  if (!parsed.host) throw new Error('The connection string has no server. Use a form like ' + CONNECTION_STRING_EXAMPLES[engine] + '.')
  if (!parsed.port) parsed.port = DEFAULT_PORTS[engine]
  return parsed
}

export interface ResolvedConnection {
  engine: DbEngine
  host: string
  port: number
  database: string
  file: string
  auth: DbAuth
  user: string
  password: string
  ssl: boolean
  readOnly: boolean
  /** Kept only for MongoDB, whose URI carries options the fields cannot. */
  connectionString: string
}

const text = (value: unknown, max: number): string | null => (typeof value === 'string' && value.length <= max && !value.includes('\0') ? value : null)

/** Checks the untrusted form data from the renderer. The first problem found comes back as a sentence. */
export function validateConnectionInput(raw: unknown): { ok: true; value: DbConnectionInput } | { ok: false; error: string } {
  if (!raw || typeof raw !== 'object') return { ok: false, error: 'The connection details are missing.' }
  const r = raw as Record<string, unknown>
  if (!isDbEngine(r.engine)) return { ok: false, error: 'Choose a database type.' }
  const name = text(r.name, MAX_NAME_LENGTH)?.trim()
  if (!name) return { ok: false, error: `Give the connection a name of up to ${MAX_NAME_LENGTH} characters.` }
  const mode: DbMode = r.mode === 'string' ? 'string' : 'details'
  const auth: DbAuth = r.auth === 'windows' && r.engine === 'sqlserver' ? 'windows' : 'password'
  const value: DbConnectionInput = {
    id: r.id === undefined ? undefined : isDbId(r.id) ? r.id : '',
    name, engine: r.engine, mode, auth,
    host: text(r.host, 253)?.trim() ?? '', port: Number(r.port) || 0,
    database: text(r.database, 128)?.trim() ?? '', file: text(r.file, 1024)?.trim() ?? '',
    user: text(r.user, 256) ?? '', password: text(r.password, 1024) ?? '',
    connectionString: text(r.connectionString, 4096)?.trim() ?? '',
    ssl: r.ssl === true, readOnly: r.readOnly !== false
  }
  if (value.id === '') return { ok: false, error: 'This connection no longer exists.' }
  if ([r.host, r.database, r.file, r.user, r.password, r.connectionString].some((v) => v !== undefined && typeof v !== 'string')) {
    return { ok: false, error: 'The connection details are not valid.' }
  }
  return { ok: true, value }
}

/** Fills the missing fields from the pasted string and checks every field a driver will use. */
export function resolveConnection(input: DbConnectionInput): { ok: true; value: ResolvedConnection } | { ok: false; error: string } {
  let base = { host: input.host, port: input.port, database: input.database, file: input.file, user: input.user, password: input.password, ssl: input.ssl, auth: input.auth }
  if (input.mode === 'string') {
    try {
      const parsed = parseConnectionString(input.engine, input.connectionString)
      base = {
        host: parsed.host, port: parsed.port, database: parsed.database, file: parsed.file, ssl: parsed.ssl || input.ssl,
        user: parsed.user, password: parsed.password, auth: input.engine === 'sqlserver' ? parsed.auth : 'password'
      }
    } catch (error) { return { ok: false, error: (error as Error).message } }
  }
  if (input.engine === 'sqlite') {
    if (!isAbsoluteFile(base.file)) return { ok: false, error: 'Use the full path of the database file, such as C:\\Data\\store.db.' }
    return { ok: true, value: { ...base, engine: 'sqlite', host: '', port: 0, database: '', auth: 'password', ssl: false, user: '', password: '', readOnly: input.readOnly, connectionString: '' } }
  }
  if (!HOST.test(base.host)) return { ok: false, error: 'Enter a valid host name or address.' }
  if (!Number.isInteger(base.port) || base.port < 1 || base.port > 65535) return { ok: false, error: 'The port must be a number from 1 to 65535.' }
  if (base.database && !DATABASE.test(base.database)) return { ok: false, error: 'The database name has characters that are not allowed.' }
  if (!base.database && input.engine === 'postgres') return { ok: false, error: 'Enter the database name.' }
  if (input.engine === 'sqlserver' && base.auth === 'windows' && !base.user) {
    return { ok: false, error: 'Windows authentication needs the Windows account, written as DOMAIN\\user, and its password.' }
  }
  return {
    ok: true,
    value: {
      ...base, file: '', engine: input.engine, readOnly: input.readOnly,
      connectionString: input.engine === 'mongodb' && input.mode === 'string' ? input.connectionString : ''
    }
  }
}

export function infoOf(id: string, input: DbConnectionInput, resolved: ResolvedConnection): DbConnectionInfo {
  const info = {
    id, name: input.name, engine: input.engine, mode: input.mode, host: resolved.host, port: resolved.port,
    database: resolved.database, file: resolved.file, auth: resolved.auth, user: resolved.user, ssl: resolved.ssl, readOnly: resolved.readOnly
  }
  return { ...info, address: connectionAddress(info) }
}

const COMMENTS_AND_LITERALS = /--[^\n]*|\/\*[\s\S]*?\*\/|'(?:[^']|'')*'|"(?:[^"]|"")*"|`[^`]*`|\[[^\]]*\]|\$(\w*)\$[\s\S]*?\$\1\$/g
const SAFE_LEADS = new Set(['SELECT', 'WITH', 'SHOW', 'DESCRIBE', 'DESC', 'EXPLAIN', 'VALUES', 'TABLE', 'PRAGMA'])
const SCANNED_LEADS = new Set(['SELECT', 'WITH', 'EXPLAIN', 'VALUES', 'TABLE'])
/** SQLite pragmas that only describe the schema, so they may take an argument in parentheses; any other pragma with an argument can change state. */
const READ_PRAGMAS = /^PRAGMA\s+(?:\w+\.)?(?:table_info|table_xinfo|table_list|index_list|index_info|index_xinfo|foreign_key_list|database_list|collation_list)\s*\(/i
const WRITE_WORDS = /\b(?:INSERT|UPDATE|DELETE|MERGE|DROP|ALTER|CREATE|TRUNCATE|GRANT|REVOKE|INTO|EXEC|EXECUTE|CALL|USE|SET|DBCC|KILL|BACKUP|RESTORE|SHUTDOWN|DENY)\b/i

/** True when the SQL could change data or structure. Unknown statements count as writes, so a doubt asks for a confirm. */
export function isWriteStatement(sql: string): boolean {
  if (/\/\*!/.test(sql) || /\\['"]/.test(sql)) return true
  const plain = sql.replace(COMMENTS_AND_LITERALS, ' ')
  for (const statement of plain.split(';')) {
    const body = statement.trim()
    if (!body) continue
    const lead = /^[(\s]*([A-Za-z]+)/.exec(body)?.[1]?.toUpperCase() ?? ''
    if (!SAFE_LEADS.has(lead)) return true
    if (SCANNED_LEADS.has(lead) && WRITE_WORDS.test(body)) return true
    if (lead === 'PRAGMA' && (body.includes('=') || (body.includes('(') && !READ_PRAGMAS.test(body)))) return true
  }
  return false
}

export type ExplainOutcome = { ok: true; sql: string } | { ok: false; error: string }

/**
 * The statement that shows how a query would run, without running it. Only one plain SELECT, WITH, VALUES or TABLE
 * statement is accepted, so a plan never touches data. SQL Server returns the query itself: its client wraps it in SHOWPLAN.
 */
export function explainSql(engine: DbEngine, sql: string): ExplainOutcome {
  if (engine === 'mongodb') return { ok: false, error: 'Execution plans are available for SQL connections.' }
  const body = sql.trim().replace(/[;\s]+$/, '')
  if (!body) return { ok: false, error: 'Write a statement to explain.' }
  const plain = body.replace(COMMENTS_AND_LITERALS, ' ')
  if (plain.includes(';')) return { ok: false, error: 'Explain one statement at a time. Select a single statement, then try again.' }
  const lead = /^[(\s]*([A-Za-z]+)/.exec(plain)?.[1]?.toUpperCase() ?? ''
  if (lead === 'EXPLAIN') return { ok: false, error: 'This is already an EXPLAIN statement. Run it normally.' }
  if (!['SELECT', 'WITH', 'VALUES', 'TABLE'].includes(lead) || isWriteStatement(body)) {
    return { ok: false, error: 'Only a SELECT query can be explained, so the plan never changes data.' }
  }
  switch (engine) {
    case 'postgres': return { ok: true, sql: `EXPLAIN (FORMAT TEXT) ${body}` }
    case 'mysql': return { ok: true, sql: `EXPLAIN ${body}` }
    case 'sqlite': return { ok: true, sql: `EXPLAIN QUERY PLAN ${body}` }
    case 'sqlserver': return { ok: true, sql: body }
  }
}

export function quoteIdentifier(engine: DbEngine, name: string): string {
  if (engine === 'mysql') return '`' + name.replace(/`/g, '``') + '`'
  if (engine === 'sqlserver') return '[' + name.replace(/\]/g, ']]') + ']'
  return '"' + name.replace(/"/g, '""') + '"'
}

/** The statement the explorer runs to show the first rows of a table. */
export function previewSql(engine: DbEngine, schema: string, table: string, limit = PREVIEW_ROWS): string {
  const target = engine === 'sqlite' || engine === 'mysql' && !schema
    ? quoteIdentifier(engine, table)
    : `${quoteIdentifier(engine, schema)}.${quoteIdentifier(engine, table)}`
  const n = Math.max(1, Math.min(MAX_RESULT_ROWS, Math.floor(limit)))
  return engine === 'sqlserver' ? `SELECT TOP ${n} * FROM ${target}` : `SELECT * FROM ${target} LIMIT ${n}`
}

/** Turns anything a driver returns into a value the grid and IPC can carry. */
export function cellOf(value: unknown): DbCell {
  if (value === null || value === undefined) return null
  if (typeof value === 'string' || typeof value === 'boolean') return value
  if (typeof value === 'number') return Number.isFinite(value) ? value : String(value)
  if (typeof value === 'bigint') return value.toString()
  if (value instanceof Date) return Number.isNaN(value.getTime()) ? null : value.toISOString()
  if (value instanceof Uint8Array) return `<binary ${value.byteLength} bytes>`
  try {
    const json = JSON.stringify(value, (_key, inner) => (typeof inner === 'bigint' ? inner.toString() : inner))
    return json === undefined ? String(value) : json.length > 2000 ? json.slice(0, 2000) + '…' : json
  } catch { return String(value) }
}

const csvField = (cell: DbCell): string => {
  const textValue = cell === null ? '' : String(cell)
  return /[",\r\n]/.test(textValue) ? '"' + textValue.replace(/"/g, '""') + '"' : textValue
}

export function toCsv(columns: readonly string[], rows: readonly DbCell[][]): string {
  return [columns.map(csvField), ...rows.map((row) => row.map(csvField))].map((line) => line.join(',')).join('\r\n')
}

export function formatDuration(ms: number): string {
  return ms < 1000 ? `${Math.max(1, Math.round(ms))} ms` : `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`
}
