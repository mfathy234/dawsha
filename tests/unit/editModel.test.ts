import { describe, expect, it } from 'vitest'
import type { DbConnectionInfo, DbOrigin } from '../../src/shared/dbConnections'
import type { EditColumn, EditInfo } from '../../src/shared/dbEdit'
import { EditModel, isCut, planEditing, type EditPlan, type Row } from '../../src/renderer/services/editModel'

const col = (name: string, type: string, kind: EditColumn['kind'], patch: Partial<EditColumn> = {}): EditColumn => ({ name, type, kind, nullable: true, readOnly: false, auto: false, hasDefault: false, ...patch })
const info: EditInfo = {
  schema: 'dbo', table: 'Customers', key: ['CustomerId'],
  columns: [col('CustomerId', 'int', 'int', { nullable: false, auto: true, readOnly: true }), col('FullName', 'nvarchar(20)', 'text', { nullable: false }), col('CreditLimit', 'decimal(10,2)', 'decimal'),
    col('IsActive', 'bit', 'bool', { nullable: false, hasDefault: true }), col('Photo', 'varbinary(20)', 'other')]
}
const columns = ['CustomerId', 'FullName', 'CreditLimit', 'IsActive', 'Photo']
const origin: DbOrigin = { schema: 'dbo', table: 'Customers', columns }
const connection = (patch: Partial<DbConnectionInfo> = {}): DbConnectionInfo => ({
  id: 'c1', name: 'Sales', engine: 'sqlserver', mode: 'details', host: 'localhost', port: 1433, database: 'Sales', file: '', auth: 'password', user: 'sa', ssl: false, readOnly: false, address: 'localhost:1433', ...patch
})

function model(): { model: EditModel; rows: Row[] } {
  const plan = planEditing(connection(), columns, origin, info) as EditPlan
  const rows: Row[] = [[1, 'Hannah Becker', 5000, 1, '<binary 4 bytes>'], [4, 'Omar Haddad', 25000.5, 1, null]]
  return { model: new EditModel(plan, 'sqlserver', 'Customers', columns.length), rows }
}

describe('planEditing', () => {
  it('allows a result that names its table and carries the key', () => {
    expect(planEditing(connection(), columns, origin, info)).toMatchObject({ editable: true, keyAt: [0] })
  })

  it('maps result columns that are aliases or computed to their table column or to nothing', () => {
    const plan = planEditing(connection(), ['id', 'who', 'x'], { schema: 'dbo', table: 'Customers', columns: ['CustomerId', 'FullName', null] }, info)
    expect(plan).toMatchObject({ editable: true, map: ['CustomerId', 'FullName', null] })
  })

  it('explains why editing is off', () => {
    expect(planEditing(connection(), columns, undefined, null)).toMatchObject({ editable: false, reason: expect.stringContaining('does not tell Dawsha which table') })
    expect(planEditing(connection({ engine: 'postgres' }), columns, undefined, null)).toMatchObject({ editable: false, reason: expect.stringContaining('not the rows of one table') })
    expect(planEditing(connection({ readOnly: true }), columns, origin, info)).toMatchObject({ editable: false, reason: expect.stringContaining('read only') })
    expect(planEditing(connection({ engine: 'mongodb' }), columns, origin, info)).toMatchObject({ editable: false, reason: expect.stringContaining('MongoDB') })
    expect(planEditing(connection(), columns, origin, { ...info, key: [], reason: 'Customers has no primary key.' })).toMatchObject({ editable: false, reason: 'Customers has no primary key.' })
    expect(planEditing(connection(), ['FullName'], { ...origin, columns: ['FullName'] }, info)).toMatchObject({ editable: false, reason: expect.stringContaining('leaves out CustomerId') })
    expect(planEditing(connection(), ['a', 'b'], { ...origin, columns: ['FullName', 'FullName'] }, info)).toMatchObject({ editable: false, reason: expect.stringContaining('twice') })
  })
})

describe('EditModel', () => {
  it('holds an edit apart from the row, and drops it when the value returns to what it was', () => {
    const { model: m, rows } = model()
    expect(m.commit(rows[0], 2, '6000.25')).toBeNull()
    expect(m.isChanged(rows[0], 2)).toBe(true)
    expect(m.value(rows[0], 2)).toBe('6000.25')
    expect(rows[0][2]).toBe(5000)
    expect(m.commit(rows[0], 2, '5000.00')).toBeNull()
    expect(m.isChanged(rows[0], 2)).toBe(false)
    expect(m.dirty).toBe(false)
  })

  it('refuses a bad value with the reason and keeps nothing', () => {
    const { model: m, rows } = model()
    expect(m.commit(rows[0], 2, '12,5k')).toMatch(/number like 12500.50/)
    expect(m.commit(rows[0], 1, 'x'.repeat(21))).toMatch(/at most 20/)
    expect(m.commit(rows[0], 3, 'maybe')).toMatch(/Use 1 or 0/)
    expect(m.dirty).toBe(false)
  })

  it('sets NULL only where the column allows it', () => {
    const { model: m, rows } = model()
    expect(m.setNull(rows[0], 2)).toBeNull()
    expect(m.value(rows[0], 2)).toBeNull()
    expect(m.setNull(rows[0], 1)).toMatch(/NOT NULL/)
  })

  it('keeps a bit written as 1 or 0 in the form the server sent', () => {
    const { model: m, rows } = model()
    m.commit(rows[0], 3, 'no')
    expect(m.value(rows[0], 3)).toBe(0)
    expect(m.pairs()[0].change).toEqual({ kind: 'update', key: { CustomerId: 1 }, set: { IsActive: 0 } })
  })

  it('blocks key identity columns, binary columns, deleted rows and cut values', () => {
    const { model: m, rows } = model()
    expect(m.blocked(rows[0], 0)).toMatch(/generated/)
    expect(m.blocked(rows[0], 4)).toMatch(/cannot be edited/)
    expect(m.blocked(rows[0], 1)).toBeNull()
    m.markDelete(rows[0])
    expect(m.blocked(rows[0], 1)).toMatch(/marked for deletion/)
    const cut: Row = [9, 'y'.repeat(5000), null, 1, null]
    expect(isCut(cut[1])).toBe(true)
    expect(m.blocked(cut, 1)).toMatch(/longer than Dawsha loaded/)
    expect(m.blocked([null, 'x', null, 1, null], 1)).toMatch(/no usable key/)
  })

  it('builds updates, inserts and deletes keyed on the original key, in that order', () => {
    const { model: m, rows } = model()
    m.markDelete(rows[1])
    const added = m.addRow()
    m.commit(added, 1, 'Mariam Saleh')
    m.commit(rows[0], 1, 'Hannah B.')
    expect(m.pairs().map((p) => p.change)).toEqual([
      { kind: 'update', key: { CustomerId: 1 }, set: { FullName: 'Hannah B.' } },
      { kind: 'insert', values: { FullName: 'Mariam Saleh' } },
      { kind: 'delete', key: { CustomerId: 4 } }
    ])
    expect(m.summary()).toBe('1 edit, 1 new row, 1 delete')
    expect(m.count).toBe(3)
  })

  it('shows what an unset cell of a new row will get, and previews the SQL', () => {
    const { model: m, rows } = model()
    const added = m.addRow()
    expect(m.placeholder(added, 0)).toBe('auto')
    expect(m.placeholder(added, 3)).toBe('default')
    m.commit(added, 1, "O'Neil")
    m.commit(rows[0], 2, '1.5')
    expect(m.previews().map((p) => p.sql)).toEqual([
      "UPDATE [dbo].[Customers] SET [CreditLimit] = N'1.5' WHERE [CustomerId] = 1;",
      "INSERT INTO [dbo].[Customers] ([FullName]) VALUES (N'O''Neil');"
    ])
  })

  it('names the new row that lacks a required value and marks it', () => {
    const { model: m } = model()
    const added = m.addRow()
    expect(m.problem()).toMatch(/FullName is required/)
    expect(m.isFailed(added, 1)).toBe(true)
  })

  it('names rows for messages by their first text, then by key', () => {
    const { model: m, rows } = model()
    expect(m.label(rows[1])).toBe('Omar Haddad')
    expect(m.label([7, '', null, 1, null])).toBe('row CustomerId 7')
    expect(m.keyText(rows[1])).toBe('CustomerId 4')
  })

  it('discards everything and returns the added rows so the grid can drop them', () => {
    const { model: m, rows } = model()
    const added = m.addRow()
    m.commit(rows[0], 1, 'x')
    m.markDelete(rows[1])
    expect(m.discard()).toEqual([added])
    expect(m.dirty).toBe(false)
  })
})
