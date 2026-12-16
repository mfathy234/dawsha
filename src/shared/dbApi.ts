import type { ApplyOutcome, DbChange, EditInfo } from './dbEdit'
import type { DbCandidate, DbColumn, DbConnectionInfo, DbOutcome, DbQueryResult, DbTableList } from './dbConnections'

export interface DbHistoryEntry { connectionId: string; sql: string; at: number; ms: number; rows: number; error?: string }

/** The renderer's door to the database views. Input is validated again in main. */
export interface DbApi {
  list(): Promise<DbConnectionInfo[]>
  save(input: unknown): Promise<DbOutcome<{ info: DbConnectionInfo }>>
  test(input: unknown): Promise<DbOutcome<{ message: string }>>
  remove(id: string): Promise<boolean>
  discover(): Promise<DbCandidate[]>
  databases(id: string): Promise<DbOutcome<{ databases: string[] }>>
  schemas(id: string, database?: string): Promise<DbOutcome<{ schemas: string[] }>>
  tables(id: string, schema: string, filter: string, database?: string): Promise<DbOutcome<{ list: DbTableList }>>
  columns(id: string, schema: string, table: string, database?: string): Promise<DbOutcome<{ columns: DbColumn[] }>>
  preview(id: string, schema: string, table: string, database?: string): Promise<DbOutcome<{ result: DbQueryResult }>>
  query(id: string, sql: string, allowWrite: boolean, database?: string): Promise<DbOutcome<{ result: DbQueryResult }>>
  editInfo(id: string, schema: string, table: string, database?: string): Promise<DbOutcome<{ info: EditInfo }>>
  apply(id: string, schema: string, table: string, changes: DbChange[], database?: string): Promise<ApplyOutcome>
  cancel(): Promise<void>
  history(id: string): Promise<DbHistoryEntry[]>
  clearHistory(id: string): Promise<void>
}
