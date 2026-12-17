import type { DbColumn, DbQueryResult, DbTableList, ResolvedConnection } from '../../shared/dbConnections'
import type { ApplyResult, EditInfo } from '../../shared/dbEdit'

/** Messages between the main process and the database utility process. Main only relays; the drivers live in the utility. */
export type HostRequest =
  | { id: number; op: 'test'; key: string; conn: ResolvedConnection }
  | { id: number; op: 'databases'; key: string; conn: ResolvedConnection }
  | { id: number; op: 'schemas'; key: string; conn: ResolvedConnection }
  | { id: number; op: 'tables'; key: string; conn: ResolvedConnection; schema: string; filter: string }
  | { id: number; op: 'columns'; key: string; conn: ResolvedConnection; schema: string; table: string }
  | { id: number; op: 'preview'; key: string; conn: ResolvedConnection; schema: string; table: string; rows: number }
  | { id: number; op: 'query'; key: string; conn: ResolvedConnection; sql: string }
  | { id: number; op: 'explain'; key: string; conn: ResolvedConnection; sql: string }
  | { id: number; op: 'editinfo'; key: string; conn: ResolvedConnection; schema: string; table: string }
  | { id: number; op: 'apply'; key: string; conn: ResolvedConnection; schema: string; table: string; changes: unknown }
  | { id: number; op: 'close'; key: string }
  | { id: number; op: 'closeAll' }

export type HostData = null | string[] | DbTableList | DbColumn[] | DbQueryResult | EditInfo | ApplyResult
export type HostReply = { id: number; ok: true; data: HostData } | { id: number; ok: false; error: string }
