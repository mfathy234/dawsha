import { ENGINE_LABELS, type DbEngine } from '../../shared/dbConnections'

interface ErrorLike { code?: unknown; errno?: unknown; message?: unknown; name?: unknown; errors?: unknown; originalError?: unknown; cause?: unknown }

function flatten(error: unknown): ErrorLike[] {
  if (!error || typeof error !== 'object') return []
  const e = error as ErrorLike
  const inner = Array.isArray(e.errors) ? e.errors.flatMap(flatten) : []
  return [e, ...inner, ...flatten(e.originalError), ...flatten(e.cause)]
}

const codeOf = (e: ErrorLike): string => String(e.code ?? e.errno ?? '')

/** True when the connection itself is gone, so the cached client must be replaced; a syntax error leaves it alone. */
export function isConnectionLoss(error: unknown): boolean {
  return flatten(error).some((e) => /^(?:ECONNRESET|EPIPE|ETIMEDOUT|ESOCKET|ECONNREFUSED|PROTOCOL_CONNECTION_LOST|57P01|57P02|57P03|08006|08003|ENOTCONN)$/.test(codeOf(e)) || (e as { fatal?: unknown }).fatal === true)
}

/** A sentence for the person using the app: what went wrong and what to check, never a stack or a secret. */
export function friendlyDbError(engine: DbEngine, error: unknown, target: { host: string; port: number; file?: string }): string {
  const chain = flatten(error)
  const codes = chain.map(codeOf)
  const text = chain.map((e) => String(e.message ?? '')).join(' ')
  const where = engine === 'sqlite' ? target.file ?? 'the file' : `${target.host}:${target.port}`
  const has = (...wanted: string[]) => codes.some((code) => wanted.includes(code))
  const label = ENGINE_LABELS[engine]
  if (has('ECONNREFUSED') || /ECONNREFUSED/.test(text)) return `Nothing is listening at ${where}. Check that ${label} is running and the port is right.`
  if (has('ENOTFOUND', 'EAI_AGAIN') || /ENOTFOUND|getaddrinfo/.test(text)) return `The host ${target.host} could not be found. Check the spelling or your network.`
  if (has('ETIMEDOUT', 'ETIMEOUT', 'ESOCKETTIMEDOUT') || /timed out|timeout/i.test(text) && /connect|selection/i.test(text)) return `${where} did not answer in time. Check the address and any firewall.`
  if (has('ECONNRESET', 'EPIPE', 'ESOCKET') && !/login|password|auth/i.test(text)) return `The connection to ${where} was closed. Check that the server accepts connections from this computer.`
  if (has('28P01', '28000', 'ER_ACCESS_DENIED_ERROR', '1045', 'ELOGIN', '18456', '18') || /authentication failed|password authentication|access denied|login failed|AuthenticationFailed/i.test(text)) {
    return 'The server refused the user name or password. Check them and try again.'
  }
  if (has('3D000', 'ER_BAD_DB_ERROR', '1049', '4060', '3D000') || /database .* does not exist|unknown database|cannot open database/i.test(text)) return 'That database does not exist on this server. Check the database name.'
  if (has('PUBLIC_KEY_RETRIEVAL_NOT_ALLOWED') || /public key/i.test(text) && /caching_sha2/i.test(text)) return 'This MySQL user signs in with caching_sha2_password, which needs a secure connection from another computer. Turn on Use SSL and try again.'
  if (/self[- ]signed|certificate|unable to verify|SSL|TLS/i.test(text)) return 'The secure connection failed. Check that the server has SSL turned on and its certificate is trusted.'
  if (has('SQLITE_CANTOPEN') || /unable to open database|no such file/i.test(text) && engine === 'sqlite') return 'The database file could not be opened. Check the path and that it is a SQLite file.'
  if (/file is not a database|not a database/i.test(text)) return 'That file is not a SQLite database.'
  if (/readonly|read-only|read only/i.test(text)) return 'The database refused the change because it is read only.'
  if (/query took longer|cancel|canceling statement|max_execution_time|exceeded/i.test(text) && /time|statement/i.test(text)) return 'The query took too long and was stopped.'
  const first = (text.split(/\r?\n/)[0] || 'Something went wrong.').replace(/\s+/g, ' ').trim()
  return first.length > 300 ? first.slice(0, 300) + '…' : first
}
