import type { EditDriver } from './editApply'
import { MAX_NODE_ITEMS, type DbColumn, type DbQueryResult, type DbTable, type DbTableList } from '../../shared/dbConnections'

export interface RunOptions { maxRows: number; timeoutMs: number; readOnly: boolean }

/** One live connection to a database server or file. Every engine implements this. */
export interface DbClient {
  databases?(): Promise<string[]>
  schemas(): Promise<string[]>
  tables(schema: string, filter: string): Promise<DbTableList>
  columns(schema: string, table: string): Promise<DbColumn[]>
  query(sql: string, options: RunOptions): Promise<DbQueryResult>
  preview(schema: string, table: string, rows: number, options: RunOptions): Promise<DbQueryResult>
  /** Engines whose plan cannot be read with an ordinary statement (SQL Server) supply their own; the others run the EXPLAIN statement as a query. */
  explain?(sql: string, options: RunOptions): Promise<DbQueryResult>
  /** Present for the SQL engines: reads a table's editable shape and runs changes in one transaction. */
  edit?: EditDriver
  close(): Promise<void>
}

/** Drivers are CommonJS; depending on how they are bundled the exports sit on the namespace or on its default. */
export const exportsOf = <T>(loaded: T & { default?: T }): T => (loaded.default && typeof loaded.default === 'object' ? loaded.default : loaded)

export const CONNECT_TIMEOUT_MS = 5000

export type Rows = (sql: string, args?: unknown[]) => Promise<unknown[][]>

export interface Dialect {
  schemas: string
  /** Returns name and type columns, at most MAX_NODE_ITEMS + 1 rows, narrowed by the filter. */
  tables: string
  columns: string
  tableArgs(schema: string, filter: string): unknown[]
  columnArgs(schema: string, table: string): unknown[]
}

const truthy = (value: unknown): boolean => value === true || value === 1 || value === '1' || value === 'PRI' || value === 't'

/** The explorer's three catalog reads, shared by every SQL engine; each engine only supplies its own SQL. */
export function catalogOf(rows: Rows, dialect: Dialect): Pick<DbClient, 'schemas' | 'tables' | 'columns'> {
  return {
    async schemas() { return (await rows(dialect.schemas)).map((row) => String(row[0])) },
    async tables(schema, filter) {
      const found = await rows(dialect.tables, dialect.tableArgs(schema, filter))
      const tables: DbTable[] = found.slice(0, MAX_NODE_ITEMS).map((row) => ({ name: String(row[0]), kind: /view/i.test(String(row[1])) ? 'view' : 'table' }))
      return { tables, more: found.length > MAX_NODE_ITEMS }
    },
    async columns(schema, table) {
      return (await rows(dialect.columns, dialect.columnArgs(schema, table))).map((row) => ({
        name: String(row[0]), type: String(row[1] ?? ''), nullable: /^(?:yes|y|true|1)$/i.test(String(row[2])), primary: truthy(row[3])
      }))
    }
  }
}

export const likeEscape = (text: string): string => text.replace(/[\\%_]/g, (c) => '\\' + c)
