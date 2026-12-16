import type { Connection, FieldPacket } from 'mysql2'
import { MAX_NODE_ITEMS, previewSql, type DbOrigin, type DbQueryResult, type ResolvedConnection } from '../../shared/dbConnections'
import { finishResult } from '../../shared/dbPayload'
import { readMysql } from './editMeta'
import type { EditDriver } from './editApply'
import { CONNECT_TIMEOUT_MS, catalogOf, exportsOf, type DbClient, type Dialect, type RunOptions } from './types'

const loopback = (host: string): boolean => /^(?:localhost|127\.\d+\.\d+\.\d+|::1|\[::1\])$/i.test(host)

const dialect: Dialect = {
  schemas: "SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT IN ('information_schema','mysql','performance_schema','sys') ORDER BY 1",
  tables: `SELECT table_name, table_type FROM information_schema.tables WHERE table_schema = ? AND (? = '' OR table_name LIKE CONCAT('%', ?, '%')) ORDER BY 1 LIMIT ${MAX_NODE_ITEMS + 1}`,
  columns: 'SELECT column_name, column_type, is_nullable, column_key FROM information_schema.columns WHERE table_schema = ? AND table_name = ? ORDER BY ordinal_position',
  tableArgs: (schema, filter) => [schema, filter, filter],
  columnArgs: (schema, table) => [schema, table]
}

type Field = FieldPacket & { orgTable?: string; orgName?: string; schema?: string; db?: string }

function originOf(fields: FieldPacket[]): DbOrigin | undefined {
  const list = fields as Field[]
  const tables = new Set(list.filter((f) => f.orgTable).map((f) => `${f.schema ?? f.db}\0${f.orgTable}`))
  if (tables.size !== 1) return undefined
  const first = list.find((f) => f.orgTable)!
  return { schema: String(first.schema ?? first.db ?? ''), table: String(first.orgTable), columns: list.map((f) => (f.orgTable ? f.orgName || null : null)) }
}

/** MySQL and MariaDB through `mysql2`. The statement streams row by row and the connection is dropped once the cap is passed. */
export async function openMysql(conn: ResolvedConnection, timeoutMs: number): Promise<DbClient> {
  const mysql = exportsOf(await import('mysql2'))
  let connection: Connection | undefined

  async function ensure(): Promise<Connection> {
    if (connection) return connection
    const next: Connection = mysql.createConnection({
      host: conn.host, port: conn.port, user: conn.user || undefined, password: conn.password || undefined, database: conn.database || undefined,
      ssl: conn.ssl ? { rejectUnauthorized: !loopback(conn.host) } : undefined, connectTimeout: CONNECT_TIMEOUT_MS, rowsAsArray: true,
      allowPublicKeyRetrieval: loopback(conn.host)
    })
    await new Promise<void>((resolve, reject) => next.connect((error) => (error ? reject(error) : resolve())))
    next.on('error', () => { if (connection === next) connection = undefined })
    connection = next
    return next
  }
  await ensure()

  const rows = async (sql: string, args: unknown[] = []) => { const live = await ensure(); return new Promise<unknown[][]>((resolve, reject) => {
    live.query({ sql, values: args, rowsAsArray: true, timeout: timeoutMs }, (error, result) => (error ? reject(error) : resolve(result as unknown as unknown[][])))
  }) }

  const exec = (live: Connection, sql: string) => new Promise<void>((resolve, reject) => live.query(sql, (error) => (error ? reject(error) : resolve())))

  const mysqlEdit: EditDriver = {
    engine: 'mysql',
    info: (schema, table) => readMysql(rows, schema, table),
    async transaction(work) {
      const live = await ensure()
      await exec(live, 'START TRANSACTION')
      try {
        const out = await work((sql, params) => new Promise<number>((resolve, reject) => {
          const values = params.map((value) => (typeof value === 'boolean' ? (value ? 1 : 0) : value)) as never
          live.execute(sql, values, (error, result) => (error ? reject(error) : resolve(Number((result as unknown as { affectedRows: unknown }).affectedRows))))
        }))
        await exec(live, 'COMMIT')
        return out
      } catch (error) {
        await exec(live, 'ROLLBACK').catch(() => undefined)
        throw error
      }
    }
  }

  async function run(sql: string, options: RunOptions): Promise<DbQueryResult> {
    const live = await ensure()
    const started = performance.now()
    if (options.readOnly) await exec(live, 'START TRANSACTION READ ONLY')
    try {
      return await new Promise<DbQueryResult>((resolve, reject) => {
        const found: unknown[][] = []
        let columns: string[] = []
        let affected: number | undefined
        let origin: DbOrigin | undefined
        let done = false
        const finish = () => {
          if (done) return
          done = true
          resolve({ ...finishResult({ columns, rows: found, ms: performance.now() - started, affected, maxRows: options.maxRows }), ...(origin ? { origin } : {}) })
        }
        const query = live.query({ sql, rowsAsArray: true, timeout: options.timeoutMs })
        query.on('error', (error: Error) => { if (!done) { done = true; reject(error) } })
        query.on('fields', (fields: FieldPacket[]) => { columns = (fields ?? []).map((field) => field.name); origin = options.readOnly ? undefined : originOf(fields ?? []) })
        query.on('result', (row: unknown) => {
          if (Array.isArray(row)) {
            found.push(row)
            if (found.length > options.maxRows) {
              // Past the cap: stop reading by dropping this connection; the next call opens a new one.
              if (connection === live) connection = undefined
              live.destroy()
              finish()
            }
          } else if (row && typeof row === 'object' && 'affectedRows' in row) affected = Number((row as { affectedRows: unknown }).affectedRows)
        })
        query.on('end', finish)
      })
    } finally {
      if (options.readOnly && connection === live) await exec(live, 'ROLLBACK').catch(() => undefined)
    }
  }

  return {
    edit: mysqlEdit,
    ...catalogOf(rows, dialect),
    query: run,
    preview: (schema, table, count, options) => run(previewSql('mysql', schema, table, count), options),
    close: async () => { connection?.destroy(); connection = undefined }
  }
}
