import { access } from 'node:fs/promises'
import {
  BROWSE_ROWS, explainSql, isDbId, isWriteStatement, MAX_SQL_LENGTH, resolveConnection, validateConnectionInput,
  type DbCandidate, type DbColumn, type DbConnectionInfo, type DbOutcome, type DbQueryResult, type DbTableList, type ResolvedConnection
} from '../../shared/dbConnections'
import { sanitizeChanges, type ApplyOutcome, type ApplyResult, type EditInfo } from '../../shared/dbEdit'
import { isSingleTableSelect } from '../../shared/dbEditSql'
import { mergeCandidates, parseDockerDatabases, type DockerRow } from '../../shared/dbDiscovery'
import type { ConnectionStore } from './connectionStore'
import type { createHostClient } from './hostClient'
import type { HostData, HostReply } from './protocol'
import type { DbHistoryEntry as HistoryEntry } from '../../shared/dbApi'
import type { QueryHistory } from './queryHistory'
import type { SavedQueries, SavedQuery } from './queryStore'
import { planText } from '../../shared/dbExport'

export interface DbServiceDeps {
  store: ConnectionStore
  host: ReturnType<typeof createHostClient>
  history: QueryHistory
  saved: SavedQueries
  /** Ports the dev-ports reader already found listening; discovery never probes the network itself. */
  listeningPorts(): Promise<number[]>
  /** The rows the Containers tab already reads. */
  containers(): Promise<DockerRow[]>
}

interface Opened { rev: number; resolved: ResolvedConnection; info: DbConnectionInfo }
const name = (value: unknown, max = 256): value is string => typeof value === 'string' && value.length <= max && !value.includes('\0')
const GONE = 'This connection no longer exists.'

/** Everything the Services database views can ask of main. Input is checked here, at the boundary, before anything is opened. */
export function createDbService(deps: DbServiceDeps) {
  const opened = new Map<string, Opened>()
  const contextKeys = new Map<string, Set<string>>()
  let revision = 0

  async function open(id: unknown): Promise<Opened | string> {
    if (!isDbId(id)) return GONE
    const cached = opened.get(id)
    if (cached) return cached
    try {
      const found = await deps.store.get(id)
      if (!found) return GONE
      const entry = { rev: ++revision, resolved: found.resolved, info: found.info }
      opened.set(id, entry)
      return entry
    } catch (error) { return (error as Error).message }
  }

  const scoped = (entry: Opened, database: unknown): ResolvedConnection | string => {
    if (database === undefined) return entry.resolved
    if (entry.info.engine !== 'sqlserver' || !name(database, 128) || !database.trim()) return 'Invalid database context.'
    return { ...entry.resolved, database }
  }
  const keyOf = (id: string, entry: Opened, conn: ResolvedConnection) => {
    const key = `${id}:${entry.rev}:${conn.database}`
    let keys = contextKeys.get(id)
    if (!keys) { keys = new Set(); contextKeys.set(id, keys) }
    keys.add(key)
    return key
  }

  async function sqliteReady(conn: ResolvedConnection): Promise<string | null> {
    if (conn.engine !== 'sqlite') return null
    try { await access(conn.file); return null } catch { return 'The database file was not found. Check the path.' }
  }

  const unwrap = <T extends HostData>(reply: HostReply): DbOutcome<{ data: T }> => (reply.ok ? { ok: true, data: reply.data as T } : { ok: false, error: reply.error })

  async function ask<T extends HostData>(id: unknown, database: unknown, build: (key: string, conn: ResolvedConnection) => Parameters<typeof deps.host.call>[0]): Promise<DbOutcome<{ data: T }>> {
    const entry = await open(id)
    if (typeof entry === 'string') return { ok: false, error: entry }
    const conn = scoped(entry, database)
    if (typeof conn === 'string') return { ok: false, error: conn }
    const missing = await sqliteReady(conn)
    if (missing) return { ok: false, error: missing }
    return unwrap<T>(await deps.host.call(build(keyOf(id as string, entry, conn), conn)))
  }

  async function forget(id: string): Promise<void> {
    const entry = opened.get(id)
    opened.delete(id)
    const keys = contextKeys.get(id)
    contextKeys.delete(id)
    if (keys?.size) await Promise.all([...keys].map((key) => deps.host.call({ op: 'close', key })))
    else if (entry) await deps.host.call({ op: 'close', key: `${id}:${entry.rev}:${entry.resolved.database}` })
  }

  return {
    list: (): Promise<DbConnectionInfo[]> => deps.store.list(),

    async save(raw: unknown): Promise<DbOutcome<{ info: DbConnectionInfo }>> {
      const checked = validateConnectionInput(raw)
      if (!checked.ok) return checked
      const saved = await deps.store.save(checked.value)
      if (saved.ok && checked.value.id) await forget(checked.value.id)
      return saved
    },

    async test(raw: unknown): Promise<DbOutcome<{ message: string }>> {
      const checked = validateConnectionInput(raw)
      if (!checked.ok) return checked
      let input
      try { input = await deps.store.withSavedPassword(checked.value) } catch (error) { return { ok: false, error: (error as Error).message } }
      const resolved = resolveConnection(input)
      if (!resolved.ok) return resolved
      const missing = await sqliteReady(resolved.value)
      if (missing) return { ok: false, error: missing }
      const key = `test:${++revision}`
      const reply = await deps.host.call({ op: 'test', key, conn: resolved.value })
      await deps.host.call({ op: 'close', key })
      return reply.ok ? { ok: true, message: 'Connection works.' } : { ok: false, error: reply.error }
    },

    async remove(id: unknown): Promise<boolean> {
      if (!isDbId(id)) return false
      const removed = await deps.store.remove(id)
      if (removed) { await forget(id); await deps.history.forget(id); await deps.saved.forget(id).catch(() => undefined) }
      return removed
    },

    async databases(id: unknown): Promise<DbOutcome<{ databases: string[] }>> {
      const entry = await open(id)
      if (typeof entry === 'string') return { ok: false, error: entry }
      if (entry.info.engine !== 'sqlserver') return { ok: false, error: 'Database switching is available for SQL Server connections.' }
      const out = await ask<string[]>(id, undefined, (key, conn) => ({ op: 'databases', key, conn }))
      return out.ok ? { ok: true, databases: out.data } : out
    },

    async schemas(id: unknown, database?: unknown): Promise<DbOutcome<{ schemas: string[] }>> {
      const out = await ask<string[]>(id, database, (key, conn) => ({ op: 'schemas', key, conn }))
      return out.ok ? { ok: true, schemas: out.data } : out
    },

    async tables(id: unknown, schema: unknown, filter: unknown, database?: unknown): Promise<DbOutcome<{ list: DbTableList }>> {
      if (!name(schema) || !name(filter, 128)) return { ok: false, error: 'Invalid request.' }
      const out = await ask<DbTableList>(id, database, (key, conn) => ({ op: 'tables', key, conn, schema, filter }))
      return out.ok ? { ok: true, list: out.data } : out
    },

    async columns(id: unknown, schema: unknown, table: unknown, database?: unknown): Promise<DbOutcome<{ columns: DbColumn[] }>> {
      if (!name(schema) || !name(table)) return { ok: false, error: 'Invalid request.' }
      const out = await ask<DbColumn[]>(id, database, (key, conn) => ({ op: 'columns', key, conn, schema, table }))
      return out.ok ? { ok: true, columns: out.data } : out
    },

    async preview(id: unknown, schema: unknown, table: unknown, database?: unknown): Promise<DbOutcome<{ result: DbQueryResult }>> {
      if (!name(schema) || !name(table)) return { ok: false, error: 'Invalid request.' }
      const out = await ask<DbQueryResult>(id, database, (key, conn) => ({ op: 'preview', key, conn, schema, table, rows: BROWSE_ROWS }))
      return out.ok ? { ok: true, result: out.data } : out
    },

    async query(id: unknown, sql: unknown, allowWrite: unknown, database?: unknown): Promise<DbOutcome<{ result: DbQueryResult }>> {
      if (typeof sql !== 'string' || !sql.trim()) return { ok: false, error: 'Write a statement to run.' }
      if (sql.length > MAX_SQL_LENGTH || sql.includes('\0')) return { ok: false, error: 'The statement is too long to run.' }
      const entry = await open(id)
      if (typeof entry === 'string') return { ok: false, error: entry }
      if (entry.info.engine === 'mongodb') return { ok: false, error: 'MongoDB connections use the collection browser; SQL does not apply.' }
      const conn = scoped(entry, database)
      if (typeof conn === 'string') return { ok: false, error: conn }
      if (isWriteStatement(sql)) {
        if (entry.info.readOnly) return { ok: false, code: 'read-only', error: `${entry.info.name} is read only, so this statement was not run. Turn off read only on the connection to change data.` }
        if (allowWrite !== true) return { ok: false, code: 'confirm', error: 'This statement changes data and needs confirmation.' }
      }
      const out = await ask<DbQueryResult>(id, database, (key, conn) => ({ op: 'query', key, conn, sql }))
      const record = (extra: Partial<HistoryEntry>) => deps.history.add({ connectionId: id as string, sql, at: Date.now(), ms: 0, rows: 0, ...extra })
      if (out.ok) {
        await record({ ms: out.data.ms, rows: out.data.rowCount })
        const { origin, ...rest } = out.data
        return { ok: true, result: origin && isSingleTableSelect(sql) ? { ...rest, origin } : rest }
      }
      await record({ error: out.error.slice(0, 300) })
      return out
    },

    /** The plan of one SELECT, never its rows: the statement is rewritten to EXPLAIN (or SHOWPLAN) and nothing else is accepted. */
    async explain(id: unknown, sql: unknown, database?: unknown): Promise<DbOutcome<{ plan: string; ms: number }>> {
      if (typeof sql !== 'string' || !sql.trim()) return { ok: false, error: 'Write a statement to explain.' }
      if (sql.length > MAX_SQL_LENGTH || sql.includes('\0')) return { ok: false, error: 'The statement is too long to explain.' }
      const entry = await open(id)
      if (typeof entry === 'string') return { ok: false, error: entry }
      const built = explainSql(entry.info.engine, sql)
      if (!built.ok) return built
      const out = await ask<DbQueryResult>(id, database, (key, conn) => ({ op: 'explain', key, conn, sql: built.sql }))
      if (!out.ok) return out
      return { ok: true, plan: planText(out.data.columns, out.data.rows) || 'The database returned no plan.', ms: out.data.ms }
    },

    async savedList(id: unknown): Promise<DbOutcome<{ queries: SavedQuery[] }>> {
      if (!isDbId(id)) return { ok: false, error: GONE }
      try { return { ok: true, queries: await deps.saved.list(id) } } catch (error) { return { ok: false, error: (error as Error).message } }
    },

    async savedSave(id: unknown, queryName: unknown, sql: unknown, idToUpdate?: unknown): Promise<DbOutcome<{ query: SavedQuery }>> {
      if (!isDbId(id) || !(await deps.store.get(id).catch(() => null))) return { ok: false, error: GONE }
      try { return await deps.saved.save(id, queryName, sql, idToUpdate) } catch (error) { return { ok: false, error: (error as Error).message } }
    },

    async savedRemove(id: unknown, queryId: unknown): Promise<DbOutcome<{ removed: boolean }>> {
      if (!isDbId(id)) return { ok: false, error: GONE }
      try { return { ok: true, removed: await deps.saved.remove(id, queryId) } } catch { return { ok: false, error: 'Dawsha could not update the saved queries on disk.' } }
    },

    async editInfo(id: unknown, schema: unknown, table: unknown, database?: unknown): Promise<DbOutcome<{ info: EditInfo }>> {
      if (!name(schema) || !name(table)) return { ok: false, error: 'Invalid request.' }
      const entry = await open(id)
      if (typeof entry === 'string') return { ok: false, error: entry }
      if (entry.info.engine === 'mongodb') return { ok: false, error: 'MongoDB documents are shown read-only for now.' }
      const out = await ask<EditInfo>(id, database, (key, conn) => ({ op: 'editinfo', key, conn, schema, table }))
      return out.ok ? { ok: true, info: out.data } : out
    },

    /** Saves the grid's changes. Everything is checked here first; the host checks the values again against the live column types. */
    async apply(id: unknown, schema: unknown, table: unknown, changes: unknown, database?: unknown): Promise<ApplyOutcome> {
      if (!name(schema) || !name(table)) return { ok: false, error: 'Invalid request.' }
      if (!sanitizeChanges(changes)) return { ok: false, error: 'The changes were not in a form Dawsha can save.' }
      const entry = await open(id)
      if (typeof entry === 'string') return { ok: false, error: entry }
      if (entry.info.engine === 'mongodb') return { ok: false, error: 'MongoDB documents are shown read-only for now.' }
      if (entry.info.readOnly) return { ok: false, code: 'read-only', error: `${entry.info.name} is read only, so nothing was changed. Turn off read only on the connection to edit rows.` }
      const out = await ask<ApplyResult>(id, database, (key, conn) => ({ op: 'apply', key, conn, schema, table, changes }))
      if (!out.ok) return out
      const { applied, failed } = out.data
      return failed ? { ok: false, error: failed.error, ...(failed.index >= 0 ? { failedIndex: failed.index } : {}) } : { ok: true, applied }
    },

    cancel(): void { deps.host.cancel() },

    history: (id: unknown): Promise<HistoryEntry[]> => (isDbId(id) ? deps.history.list(id) : Promise.resolve([])),

    async clearHistory(id: unknown): Promise<void> { if (isDbId(id)) await deps.history.clear(id) },

    /** Reads what is already known about this computer; nothing is probed and nothing authenticates. */
    async discover(): Promise<DbCandidate[]> {
      const [ports, containers] = await Promise.all([deps.listeningPorts().catch(() => []), deps.containers().catch(() => [])])
      return mergeCandidates(ports, parseDockerDatabases(containers))
    },

    async dispose(): Promise<void> {
      deps.host.dispose()
      await deps.history.flush()
    }
  }
}

export type DbService = ReturnType<typeof createDbService>
