import { EditError, sanitizeChanges, type ApplyResult, type DbChange, type EditInfo } from '../../shared/dbEdit'
import { buildStatements, type SqlEngine } from '../../shared/dbEditSql'

export type Exec = (sql: string, params: unknown[]) => Promise<number>

/** What an engine adds to a client so rows can be changed: the catalog read, and one transaction around the statements. */
export interface EditDriver {
  engine: SqlEngine
  info(schema: string, table: string): Promise<EditInfo>
  /** Commits when the work returns and rolls back when it throws. `exec` returns the rows the statement affected. */
  transaction<T>(work: (exec: Exec) => Promise<T>): Promise<T>
}

/** The server's own words for a failed statement, with its error number, so a duplicate key reads like it does in a SQL tool. */
export function serverMessage(error: unknown): string {
  const e = error as { number?: number; class?: number; state?: number; code?: unknown; errno?: number; sqlMessage?: string; message?: string; detail?: string; originalError?: { info?: { number?: number; class?: number; state?: number; message?: string } } }
  const info = e.originalError?.info
  const number = e.number ?? info?.number
  if (typeof number === 'number') return `Msg ${number}, Level ${e.class ?? info?.class ?? 16}, State ${e.state ?? info?.state ?? 1}: ${info?.message ?? e.message ?? 'The statement failed.'}`
  if (typeof e.errno === 'number' && e.sqlMessage) return `Error ${e.errno}: ${e.sqlMessage}`
  if (typeof e.code === 'string' && /^[0-9A-Z]{5}$/.test(e.code) && e.message) return `${e.message}${e.detail ? ` ${e.detail}` : ''} (SQLSTATE ${e.code})`
  return (e.message ?? 'The statement failed.').replace(/\s+/g, ' ').trim()
}

const noun = (n: number): string => `${n} ${n === 1 ? 'row' : 'rows'}`

/**
 * Applies the changes in one transaction. Every value is checked against the live column types first, every statement
 * takes parameters, and an update or delete that does not touch exactly one row rolls everything back.
 */
export async function applyChanges(driver: EditDriver, schema: string, table: string, raw: unknown): Promise<ApplyResult> {
  const changes = sanitizeChanges(raw)
  if (!changes) throw new Error('The changes were not in a form Dawsha can save.')
  const info = await driver.info(schema, table)
  if (info.reason && !info.key.length) return { applied: 0, failed: { index: -1, error: info.reason } }
  let statements
  try { statements = buildStatements(driver.engine, info, changes) } catch (error) {
    if (error instanceof EditError) return { applied: 0, failed: { index: error.index, error: error.message } }
    throw error
  }
  let at = -1
  try {
    await driver.transaction(async (exec) => {
      for (const statement of statements) {
        at = statement.change
        const affected = await exec(statement.sql, statement.params)
        const kind = changes[statement.change].kind
        if (affected !== 1) throw new EditError(kind === 'insert' ? 'The row was not added.' : `This ${kind} matched ${noun(affected)} instead of one, so nothing was changed. Reload the rows and try again.`, statement.change)
      }
    })
  } catch (error) {
    return { applied: 0, failed: { index: error instanceof EditError ? error.index : at, error: error instanceof EditError ? error.message : serverMessage(error) } }
  }
  return { applied: statements.length }
}

export type { DbChange }
