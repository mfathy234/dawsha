import type PgCursor from 'pg-cursor'
import { MAX_NODE_ITEMS, previewSql, type DbOrigin, type DbQueryResult, type ResolvedConnection } from '../../shared/dbConnections'
import { finishResult } from '../../shared/dbPayload'
import { readPostgres } from './editMeta'
import type { EditDriver } from './editApply'
import { CONNECT_TIMEOUT_MS, catalogOf, exportsOf, type DbClient, type Dialect, type RunOptions } from './types'

const loopback = (host: string): boolean => /^(?:localhost|127\.\d+\.\d+\.\d+|::1|\[::1\])$/i.test(host)

const dialect: Dialect = {
  schemas: "SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT IN ('pg_catalog','information_schema') AND schema_name NOT LIKE 'pg\\_toast%' AND schema_name NOT LIKE 'pg\\_temp%' ORDER BY 1",
  tables: `SELECT table_name, table_type FROM information_schema.tables WHERE table_schema = $1 AND ($2 = '' OR table_name ILIKE '%' || $2 || '%') ORDER BY 1 LIMIT ${MAX_NODE_ITEMS + 1}`,
  columns: `SELECT c.column_name, c.data_type, c.is_nullable, EXISTS (
    SELECT 1 FROM information_schema.key_column_usage k JOIN information_schema.table_constraints t
      ON t.constraint_name = k.constraint_name AND t.table_schema = k.table_schema
    WHERE t.constraint_type = 'PRIMARY KEY' AND k.table_schema = c.table_schema AND k.table_name = c.table_name AND k.column_name = c.column_name)
    FROM information_schema.columns c WHERE c.table_schema = $1 AND c.table_name = $2 ORDER BY c.ordinal_position`,
  tableArgs: (schema, filter) => [schema, filter],
  columnArgs: (schema, table) => [schema, table]
}

/** PostgreSQL through `pg`. Results stream through a cursor, so a huge table never fills memory. */
export async function openPostgres(conn: ResolvedConnection, timeoutMs: number): Promise<DbClient> {
  const pg = exportsOf(await import('pg'))
  const cursorModule = (await import('pg-cursor')) as unknown as { default?: typeof PgCursor } & typeof PgCursor
  const Cursor = cursorModule.default ?? cursorModule
  const client = new pg.Client({
    host: conn.host, port: conn.port, user: conn.user || undefined, password: conn.password || undefined, database: conn.database,
    ssl: conn.ssl ? { rejectUnauthorized: !loopback(conn.host) } : undefined,
    connectionTimeoutMillis: CONNECT_TIMEOUT_MS, statement_timeout: timeoutMs, application_name: 'Dawsha'
  })
  client.on('error', () => {})
  await client.connect()

  const rows = async (sql: string, args: unknown[] = []) => (await client.query({ text: sql, values: args, rowMode: 'array' })).rows as unknown[][]

  async function originOf(fields: { tableID?: number; columnID?: number }[]): Promise<DbOrigin | undefined> {
    const tables = [...new Set(fields.map((f) => f.tableID).filter((id): id is number => !!id))]
    if (tables.length !== 1) return undefined
    const found = await rows('SELECT n.nspname, c.relname, a.attnum, a.attname FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped', [tables[0]])
    if (!found.length) return undefined
    return { schema: String(found[0][0]), table: String(found[0][1]), columns: fields.map((f) => (f.tableID === tables[0] ? (found.find((r) => Number(r[2]) === f.columnID)?.[3] as string | undefined) ?? null : null)) }
  }

  const pgEdit: EditDriver = {
    engine: 'postgres',
    info: (schema, table) => readPostgres(rows, schema, table),
    async transaction(work) {
      await client.query('BEGIN')
      try {
        const out = await work(async (sql, params) => (await client.query({ text: sql, values: params })).rowCount ?? 0)
        await client.query('COMMIT')
        return out
      } catch (error) {
        await client.query('ROLLBACK').catch(() => undefined)
        throw error
      }
    }
  }

  async function run(sql: string, options: RunOptions): Promise<DbQueryResult> {
    const started = performance.now()
    if (options.readOnly) await client.query('BEGIN READ ONLY')
    try {
      const cursor = client.query(new Cursor(sql, [], { rowMode: 'array' }))
      const { found, fields, affected, meta } = await new Promise<{ found: unknown[][]; fields: string[]; affected?: number; meta: { tableID?: number; columnID?: number }[] }>((resolve, reject) => {
        cursor.read(options.maxRows + 1, (error, batch, result) => {
          if (error) return reject(error)
          const names = (result?.fields ?? []).map((field) => field.name)
          resolve({ found: batch as unknown[][], fields: names, affected: names.length ? undefined : (result?.rowCount ?? 0), meta: result?.fields ?? [] })
        })
      })
      await new Promise<void>((resolve) => cursor.close(() => resolve()))
      const origin = fields.length && !options.readOnly ? await originOf(meta).catch(() => undefined) : undefined
      return { ...finishResult({ columns: fields, rows: found, ms: performance.now() - started, affected, maxRows: options.maxRows }), ...(origin ? { origin } : {}) }
    } finally {
      if (options.readOnly) await client.query('ROLLBACK').catch(() => undefined)
    }
  }

  return {
    edit: pgEdit,
    ...catalogOf(rows, dialect),
    query: run,
    preview: (schema, table, count, options) => run(previewSql('postgres', schema, table, count), options),
    close: () => client.end()
  }
}
