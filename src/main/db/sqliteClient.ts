import { MAX_NODE_ITEMS, previewSql, type DbColumn, type DbQueryResult } from '../../shared/dbConnections'
import { finishResult } from '../../shared/dbPayload'
import { likeEscape, type DbClient, type RunOptions } from './types'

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
    statement.setReturnArrays(true)
    const rows: unknown[][] = []
    for (const row of statement.iterate()) {
      rows.push(row as unknown as unknown[])
      if (rows.length > options.maxRows) break
    }
    return finishResult({ columns, rows, ms: performance.now() - started, maxRows: options.maxRows })
  }

  return {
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
