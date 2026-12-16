import { describe, expect, it } from 'vitest'
import { kindOf, type EditColumn, type EditInfo } from '../../src/shared/dbEdit'
import { applyChanges, serverMessage, type EditDriver, type Exec } from '../../src/main/db/editApply'

const col = (name: string, type: string, patch: Partial<EditColumn> = {}): EditColumn => ({ name, type, kind: kindOf('postgres', type), nullable: true, readOnly: false, auto: false, hasDefault: false, ...patch })
const info: EditInfo = { schema: 'public', table: 'people', key: ['id'], columns: [col('id', 'integer', { nullable: false, auto: true, hasDefault: true }), col('name', 'text', { nullable: false }), col('email', 'text')] }

interface Log { events: string[]; sql: string[] }

function driver(log: Log, affected: (sql: string, params: unknown[]) => number | Error, meta: EditInfo = info): EditDriver {
  return {
    engine: 'postgres',
    async info() { return meta },
    async transaction(work) {
      log.events.push('BEGIN')
      try {
        const exec: Exec = async (sql, params) => {
          log.sql.push(sql)
          const result = affected(sql, params)
          if (result instanceof Error) throw result
          return result
        }
        const out = await work(exec)
        log.events.push('COMMIT')
        return out
      } catch (error) { log.events.push('ROLLBACK'); throw error }
    }
  }
}

const log = (): Log => ({ events: [], sql: [] })

describe('applyChanges', () => {
  it('runs every statement in one transaction and commits', async () => {
    const l = log()
    const out = await applyChanges(driver(l, () => 1), 'public', 'people', [
      { kind: 'update', key: { id: 1 }, set: { name: 'Ann' } }, { kind: 'insert', values: { name: 'Bo' } }, { kind: 'delete', key: { id: 3 } }
    ])
    expect(out).toEqual({ applied: 3 })
    expect(l.events).toEqual(['BEGIN', 'COMMIT'])
    expect(l.sql).toHaveLength(3)
  })

  it('rolls everything back when an update touches no row, and names the change', async () => {
    const l = log()
    const out = await applyChanges(driver(l, (sql) => (sql.startsWith('UPDATE') ? 0 : 1)), 'public', 'people', [
      { kind: 'insert', values: { name: 'Bo' } }, { kind: 'update', key: { id: 99 }, set: { name: 'Ann' } }
    ])
    expect(out.applied).toBe(0)
    expect(out.failed).toMatchObject({ index: 1, error: expect.stringContaining('0 rows instead of one') })
    expect(l.events).toEqual(['BEGIN', 'ROLLBACK'])
  })

  it('rolls back when a delete would remove more than one row', async () => {
    const l = log()
    const out = await applyChanges(driver(l, () => 2), 'public', 'people', [{ kind: 'delete', key: { id: 1 } }])
    expect(out.failed).toMatchObject({ index: 0, error: expect.stringContaining('2 rows') })
    expect(l.events).toEqual(['BEGIN', 'ROLLBACK'])
  })

  it('rolls back and reports the server message when a statement fails', async () => {
    const l = log()
    const duplicate = Object.assign(new Error('Violation of PRIMARY KEY constraint'), { number: 2627, class: 14, state: 1 })
    const out = await applyChanges(driver(l, (sql) => (sql.startsWith('INSERT') ? duplicate : 1)), 'public', 'people', [
      { kind: 'update', key: { id: 1 }, set: { name: 'Ann' } }, { kind: 'insert', values: { name: 'Bo' } }
    ])
    expect(out.failed).toEqual({ index: 1, error: 'Msg 2627, Level 14, State 1: Violation of PRIMARY KEY constraint' })
    expect(l.events).toEqual(['BEGIN', 'ROLLBACK'])
  })

  it('checks every value before it opens a transaction', async () => {
    const l = log()
    const out = await applyChanges(driver(l, () => 1), 'public', 'people', [
      { kind: 'update', key: { id: 1 }, set: { name: 'Ann' } }, { kind: 'update', key: { id: 2 }, set: { id: 'abc' } }
    ])
    expect(out.failed).toMatchObject({ index: 1, error: expect.stringContaining('whole number') })
    expect(l.events).toEqual([])
  })

  it('refuses a table with no usable key and a malformed change list', async () => {
    const l = log()
    const keyless = { ...info, key: [], reason: 'people has no primary key.' }
    expect((await applyChanges(driver(l, () => 1, keyless), 'public', 'people', [{ kind: 'delete', key: { id: 1 } }])).failed?.error).toBe('people has no primary key.')
    await expect(applyChanges(driver(l, () => 1), 'public', 'people', [{ kind: 'drop table' }])).rejects.toThrow(/not in a form/)
    expect(l.events).toEqual([])
  })
})

describe('serverMessage', () => {
  it('formats each engine the way its own tools do', () => {
    expect(serverMessage({ number: 515, class: 16, state: 2, message: 'Cannot insert NULL' })).toBe('Msg 515, Level 16, State 2: Cannot insert NULL')
    expect(serverMessage({ errno: 1062, sqlMessage: "Duplicate entry '1' for key 'PRIMARY'" })).toBe("Error 1062: Duplicate entry '1' for key 'PRIMARY'")
    expect(serverMessage({ code: '23505', message: 'duplicate key value violates unique constraint "p"', detail: 'Key (id)=(1) already exists.' })).toBe('duplicate key value violates unique constraint "p" Key (id)=(1) already exists. (SQLSTATE 23505)')
    expect(serverMessage(new Error('UNIQUE constraint failed: orders.id'))).toBe('UNIQUE constraint failed: orders.id')
  })
})
