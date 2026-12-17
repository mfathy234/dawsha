import { MAX_RESULT_ROWS, QUERY_TIMEOUT_MS, type ResolvedConnection } from '../../shared/dbConnections'
import { applyChanges } from './editApply'
import { friendlyDbError, isConnectionLoss } from './errors'
import { openMongo } from './mongoClient'
import { openMysql } from './mysqlClient'
import { openPostgres } from './pgClient'
import { openSqlServer } from './mssqlClient'
import { openSqlite } from './sqliteClient'
import type { HostReply, HostRequest } from './protocol'
import type { DbClient, RunOptions } from './types'

export const CLIENT_IDLE_MS = 5 * 60_000

export type Opener = (conn: ResolvedConnection, timeoutMs: number) => Promise<DbClient>

/** Each driver is imported inside its opener, so an engine nobody uses never loads. */
export const openClient: Opener = (conn, timeoutMs) => {
  switch (conn.engine) {
    case 'postgres': return openPostgres(conn, timeoutMs)
    case 'mysql': return openMysql(conn, timeoutMs)
    case 'sqlserver': return openSqlServer(conn, timeoutMs)
    case 'mongodb': return openMongo(conn, timeoutMs)
    case 'sqlite': return openSqlite(conn.file, conn.readOnly)
  }
}

const editor = (client: DbClient) => {
  if (!client.edit) throw new Error('Rows of this kind of connection cannot be edited here.')
  return client.edit
}

interface Entry { client: Promise<DbClient>; timer?: ReturnType<typeof setTimeout> }

/** Runs in the database utility process: one client per saved connection, closed after five idle minutes. */
export function createHost(open: Opener = openClient, idleMs = CLIENT_IDLE_MS) {
  const entries = new Map<string, Entry>()
  const lanes = new Map<string, Promise<unknown>>()

  function inLane<T>(key: string, run: () => Promise<T>): Promise<T> {
    const result = (lanes.get(key) ?? Promise.resolve()).then(run, run)
    const tail = result.catch(() => undefined)
    lanes.set(key, tail)
    void tail.then(() => { if (lanes.get(key) === tail) lanes.delete(key) })
    return result
  }

  async function drop(key: string): Promise<void> {
    const entry = entries.get(key)
    if (!entry) return
    entries.delete(key)
    clearTimeout(entry.timer)
    try { await (await entry.client).close() } catch { /* already closed */ }
  }

  function acquire(key: string, conn: ResolvedConnection): Promise<DbClient> {
    let entry = entries.get(key)
    if (!entry) {
      const client = open(conn, QUERY_TIMEOUT_MS)
      entry = { client }
      entries.set(key, entry)
      client.catch(() => { if (entries.get(key)?.client === client) entries.delete(key) })
    }
    clearTimeout(entry.timer)
    entry.timer = setTimeout(() => void drop(key), idleMs)
    entry.timer.unref?.()
    return entry.client
  }

  const optionsOf = (conn: ResolvedConnection): RunOptions => ({ maxRows: MAX_RESULT_ROWS, timeoutMs: QUERY_TIMEOUT_MS, readOnly: conn.readOnly })

  function handle(request: HostRequest): Promise<HostReply> {
    if (request.op === 'closeAll' || request.op === 'close') return handleNow(request)
    return inLane(request.key, () => handleNow(request))
  }

  async function handleNow(request: HostRequest): Promise<HostReply> {
    if (request.op === 'closeAll') {
      await Promise.all([...entries.keys()].map(drop))
      return { id: request.id, ok: true, data: null }
    }
    if (request.op === 'close') {
      await drop(request.key)
      return { id: request.id, ok: true, data: null }
    }
    const { conn } = request
    try {
      const client = await acquire(request.key, conn)
      switch (request.op) {
        case 'test': return { id: request.id, ok: true, data: await client.schemas().then(() => null) }
        case 'databases': return { id: request.id, ok: true, data: await client.databases?.() ?? [] }
        case 'schemas': return { id: request.id, ok: true, data: await client.schemas() }
        case 'tables': return { id: request.id, ok: true, data: await client.tables(request.schema, request.filter) }
        case 'columns': return { id: request.id, ok: true, data: await client.columns(request.schema, request.table) }
        case 'preview': return { id: request.id, ok: true, data: await client.preview(request.schema, request.table, request.rows, optionsOf(conn)) }
        case 'editinfo': return { id: request.id, ok: true, data: await editor(client).info(request.schema, request.table) }
        case 'apply': return { id: request.id, ok: true, data: await applyChanges(editor(client), request.schema, request.table, request.changes) }
        case 'explain': return { id: request.id, ok: true, data: await (client.explain ? client.explain(request.sql, optionsOf(conn)) : client.query(request.sql, optionsOf(conn))) }
        case 'query': return { id: request.id, ok: true, data: await client.query(request.sql, optionsOf(conn)) }
      }
    } catch (error) {
      if (isConnectionLoss(error) || !entries.has(request.key)) await drop(request.key)
      return { id: request.id, ok: false, error: friendlyDbError(conn.engine, error, { host: conn.host, port: conn.port, file: conn.file }) }
    }
  }

  return { handle, closeAll: () => Promise.all([...entries.keys()].map(drop)).then(() => undefined) }
}
