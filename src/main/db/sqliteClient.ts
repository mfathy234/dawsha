import { MAX_NODE_ITEMS, previewSql, type DbColumn, type DbQueryResult } from '../../shared/dbConnections'
import { finishResult } from '../../shared/dbPayload'
import type { DbOrigin } from '../../shared/dbConnections'
import { sqliteInfo } from './editMeta'
import type { EditDriver } from './editApply'
import { likeEscape, type DbClient, type RunOptions } from './types'

interface Origin { column: string | null; table: string | null; database: string | null }

function originOf(columns: Origin[]): DbOrigin | undefined {
  const tables = new Set(columns.map((c) => c.table).filter((t): t is string => !!t))
  if (tables.size !== 1 || columns.some((c) => c.table && c.database !== 'main')) return undefined
  return { schema: 'main', table: [...tables][0], columns: columns.map((c) => (c.table ? c.column : null)) }
}

/** SQLite through Node's built-in driver. It is synchronous, so it only ever runs in the database utility process. */
export async function openSqlite(file: string, readOnly: boolean): Promise<DbClient> {
  const { DatabaseSync } = await import('node:sqlite')
  const db = new DatabaseSync(file, { readOnly, open: true })

  function run(sql: string, options: RunOptions): DbQueryResult {
    const started = performance.now()
    const statement = db.prepare(sql)
    const columns = statement.columns().map((column) => column.name)
    if (!columns.length) {
      const info = statement.run()
      return finishResult({ columns: [], rows: [], ms: performance.now() - started, affected: Number(info.changes) })
    }
    const origin = originOf(statement.columns() as unknown as Origin[])
    statement.setReturnArrays(true)
    const rows: unknown[][] = []
    for (const row of statement.iterate()) {
      rows.push(row as unknown as unknown[])
      if (rows.length > options.maxRows) break
    }
    return { ...finishResult({ columns, rows, ms: performance.now() - started, maxRows: options.maxRows }), ...(origin ? { origin } : {}) }
  }

  const bindable = (value: unknown) => (typeof value === 'boolean' ? (value ? 1 : 0) : value) as null | number | string
  const sqliteEdit: EditDriver = {
    engine: 'sqlite',
    async info(_schema, table) {
      const kind = db.prepare("SELECT type FROM sqlite_master WHERE name = ? COLLATE NOCASE AND type IN ('table','view')").get(table) as { type: string } | undefined
      const columns = db.prepare('SELECT name, type, "notnull" AS nn, dflt_value AS dflt, pk, hidden FROM pragma_table_xinfo(?)').all(table) as unknown as Parameters<typeof sqliteInfo>[2]
      const indexes = (db.prepare('SELECT name FROM pragma_index_list(?) WHERE "unique" = 1 AND partial = 0').all(table) as { name: string }[]).map((index) => ({
        name: index.name,
        columns: (db.prepare('SELECT name FROM pragma_index_info(?) ORDER BY seqno').all(index.name) as { name: string | null }[]).map((c) => c.name ?? '\0expression')
      }))
      return sqliteInfo(table, kind?.type === 'table', columns, indexes)
    },
    async transaction(work) {
      db.exec('BEGIN')
      try {
        const out = await work(async (sql, params) => Number(db.prepare(sql).run(...params.map(bindable)).changes))
        db.exec('COMMIT')
        return out
      } catch (error) {
        try { db.exec('ROLLBACK') } catch { /* nothing to undo */ }
        throw error
      }
    }
  }

  return {
    edit: sqliteEdit,
    async schemas() { return ['main'] },
    async tables(_schema, filter) {
      const rows = db.prepare(
        "SELECT name, type FROM sqlite_master WHERE type IN ('table','view') AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND name LIKE ? ESCAPE '\\' ORDER BY name LIMIT ?"
      ).all('%' + likeEscape(filter) + '%', MAX_NODE_ITEMS + 1) as { name: string; type: string }[]
      return { tables: rows.slice(0, MAX_NODE_ITEMS).map((r) => ({ name: r.name, kind: r.type === 'view' ? 'view' : 'table' })), more: rows.length > MAX_NODE_ITEMS }
    },
    async columns(_schema, table): Promise<DbColumn[]> {
      const rows = db.prepare('SELECT name, type, "notnull" AS nn, pk FROM pragma_table_info(?)').all(table) as { name: string; type: string; nn: number; pk: number }[]
      return rows.map((r) => ({ name: r.name, type: r.type, nullable: !r.nn, primary: r.pk > 0 }))
    },
    async query(sql, options) { return run(sql, options) },
    async preview(schema, table, rows, options) { return run(previewSql('sqlite', schema, table, rows), options) },
    async close() { db.close() }
  }
}
