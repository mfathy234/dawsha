import type { ConnectionPool, config as MssqlConfig } from 'mssql'
import { MAX_NODE_ITEMS, previewSql, type DbQueryResult, type ResolvedConnection } from '../../shared/dbConnections'
import { finishResult } from '../../shared/dbPayload'
import { readSqlServer } from './editMeta'
import type { EditDriver } from './editApply'
import { CONNECT_TIMEOUT_MS, catalogOf, exportsOf, type DbClient, type RunOptions } from './types'

const loopback = (host: string): boolean => /^(?:localhost|127\.\d+\.\d+\.\d+|::1|\[::1\])$/i.test(host)

/** `DOMAIN\user` or `user@domain` into the pieces NTLM wants. */
export function windowsAccount(account: string): { domain: string; user: string } {
  const slash = account.indexOf('\\')
  if (slash > 0) return { domain: account.slice(0, slash), user: account.slice(slash + 1) }
  const at = account.indexOf('@')
  return at > 0 ? { domain: account.slice(at + 1), user: account.slice(0, at) } : { domain: '', user: account }
}

const PK = `EXISTS (SELECT 1 FROM information_schema.key_column_usage k JOIN information_schema.table_constraints t
  ON t.constraint_name = k.constraint_name AND t.table_schema = k.table_schema
  WHERE t.constraint_type = 'PRIMARY KEY' AND k.table_schema = c.table_schema AND k.table_name = c.table_name AND k.column_name = c.column_name)`

/**
 * SQL Server through `mssql` (tedious, pure JavaScript). Windows authentication is NTLM with the Windows account and
 * password: integrated single sign-on needs a native module, which this app does not ship.
 */
export async function openSqlServer(conn: ResolvedConnection, timeoutMs: number): Promise<DbClient> {
  const mssql = exportsOf(await import('mssql'))
  const account = conn.auth === 'windows' ? windowsAccount(conn.user) : { domain: '', user: conn.user }
  const config: MssqlConfig = {
    server: conn.host, port: conn.port, database: conn.database || undefined, user: account.user, password: conn.password,
    domain: account.domain || undefined, connectionTimeout: CONNECT_TIMEOUT_MS, requestTimeout: timeoutMs,
    options: { encrypt: conn.ssl, trustServerCertificate: loopback(conn.host) || !conn.ssl, readOnlyIntent: conn.readOnly },
    pool: { max: 2, min: 0 }
  }
  const pool: ConnectionPool = await new mssql.ConnectionPool(config).connect()
  pool.on('error', () => {})

  const rows = async (sql: string, args: unknown[] = []) => {
    const request = pool.request()
    request.arrayRowMode = true
    args.forEach((value, index) => request.input('p' + (index + 1), value))
    const result = await request.query(sql)
    return (result.recordset ?? []) as unknown as unknown[][]
  }

  const sqlServerEdit: EditDriver = {
    engine: 'sqlserver',
    info: (schema, table) => readSqlServer(rows, schema, table),
    async transaction(work) {
      const transaction = new mssql.Transaction(pool)
      await transaction.begin()
      try {
        const out = await work(async (sql, params) => {
          const request = new mssql.Request(transaction)
          params.forEach((value, index) => request.input('p' + (index + 1), value))
          const result = await request.query(`${sql}; SELECT @@ROWCOUNT AS affected`)
          return Number((result.recordset as unknown as { affected?: number }[] | undefined)?.[0]?.affected ?? 0)
        })
        await transaction.commit()
        return out
      } catch (error) {
        await transaction.rollback().catch(() => undefined)
        throw error
      }
    }
  }

  function run(sql: string, options: RunOptions): Promise<DbQueryResult> {
    const started = performance.now()
    return new Promise<DbQueryResult>((resolve, reject) => {
      const request = pool.request()
      request.stream = true
      request.arrayRowMode = true
      const found: unknown[][] = []
      let columns: string[] = []
      let affected: number | undefined
      let done = false
      const finish = () => {
        if (done) return
        done = true
        resolve(finishResult({ columns, rows: found, ms: performance.now() - started, affected, maxRows: options.maxRows }))
      }
      request.on('recordset', (meta: Record<string, { index: number; name: string }>) => {
        if (columns.length) return
        columns = Object.values(meta).sort((a, b) => a.index - b.index).map((column) => column.name)
      })
      request.on('row', (row: unknown[]) => {
        if (done) return
        found.push(row)
        if (found.length > options.maxRows) { request.cancel(); finish() }
      })
      request.on('rowsaffected', (count: number) => { affected = (affected ?? 0) + count })
      request.on('error', (error: Error) => { if (!done) { done = true; reject(error) } })
      request.on('done', finish)
      request.query(sql)
    })
  }

  /** SHOWPLAN is a session setting that needs a batch of its own, so the three steps share one pinned connection. While it is on, the query is compiled but never run. */
  async function explain(sql: string, options: RunOptions): Promise<DbQueryResult> {
    const started = performance.now()
    const transaction = new mssql.Transaction(pool)
    await transaction.begin()
    let on = false
    try {
      await new mssql.Request(transaction).batch('SET SHOWPLAN_TEXT ON')
      on = true
      const request = new mssql.Request(transaction)
      request.arrayRowMode = true
      const result = await request.batch(sql)
      const sets = (result.recordsets ?? []) as unknown as unknown[][][]
      const found = sets.flat().slice(0, options.maxRows)
      return finishResult({ columns: ['Execution plan'], rows: found.map((row) => [row[0]]), ms: performance.now() - started, maxRows: options.maxRows })
    } finally {
      if (on) await new mssql.Request(transaction).batch('SET SHOWPLAN_TEXT OFF').catch(() => undefined)
      await transaction.rollback().catch(() => undefined)
    }
  }

  return {
    edit: sqlServerEdit,
    explain,
    async databases() {
      return (await rows("SELECT name FROM sys.databases WHERE state = 0 AND HAS_DBACCESS(name) = 1 ORDER BY name")).map((row) => String(row[0]))
    },
    ...catalogOf(rows, {
      schemas: "SELECT name FROM sys.schemas WHERE name NOT IN ('sys','INFORMATION_SCHEMA','guest') AND schema_id < 16384 ORDER BY name",
      tables: `SELECT TOP ${MAX_NODE_ITEMS + 1} table_name, table_type FROM information_schema.tables WHERE table_schema = @p1 AND (@p2 = '' OR table_name LIKE '%' + @p3 + '%') ORDER BY 1`,
      columns: `SELECT c.column_name, c.data_type, c.is_nullable, CASE WHEN ${PK} THEN 1 ELSE 0 END FROM information_schema.columns c WHERE c.table_schema = @p1 AND c.table_name = @p2 ORDER BY c.ordinal_position`,
      tableArgs: (schema, filter) => [schema, filter, filter.replace(/[[%_]/g, (c) => '[' + c + ']')],
      columnArgs: (schema, table) => [schema, table]
    }),
    query: run,
    preview: (schema, table, count, options) => run(previewSql('sqlserver', schema, table, count), options),
    close: () => pool.close()
  }
}
