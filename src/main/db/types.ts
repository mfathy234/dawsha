import type { DbColumn, DbQueryResult, DbSchemaTree } from '../../shared/dbConnections'

export interface RunOptions { maxRows: number; timeoutMs: number; readOnly: boolean }

/** One live connection to a database server or file. Every engine implements this. */
export interface DbClient {
  schema(): Promise<DbSchemaTree>
  columns(schema: string, table: string): Promise<DbColumn[]>
  query(sql: string, options: RunOptions): Promise<DbQueryResult>
  preview(schema: string, table: string, rows: number, options: RunOptions): Promise<DbQueryResult>
  close(): Promise<void>
}

/** Drivers are CommonJS; depending on how they are bundled the exports sit on the namespace or on its default. */
export const exportsOf = <T>(loaded: T & { default?: T }): T => (loaded.default && typeof loaded.default === 'object' ? loaded.default : loaded)

export interface SchemaRow { schema: string; table: string; kind: string }

export function treeOf(rows: readonly SchemaRow[], fallbackSchemas: readonly string[] = []): DbSchemaTree {
  const schemas = new Map<string, DbSchemaTree['schemas'][number]['tables']>(fallbackSchemas.map((name) => [name, []]))
  for (const row of rows) {
    const list = schemas.get(row.schema) ?? []
    list.push({ name: row.table, kind: /view/i.test(row.kind) ? 'view' : 'table' })
    schemas.set(row.schema, list)
  }
  return { schemas: [...schemas].map(([name, tables]) => ({ name, tables })) }
}
