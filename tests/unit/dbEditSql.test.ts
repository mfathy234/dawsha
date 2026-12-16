import { describe, expect, it } from 'vitest'
import { kindOf, type DbChange, type EditColumn, type EditInfo } from '../../src/shared/dbEdit'
import { buildStatements, isSingleTableSelect, previewStatement, quoteIdent, quoteTable, type SqlEngine } from '../../src/shared/dbEditSql'

const col = (engine: SqlEngine, name: string, type: string, patch: Partial<EditColumn> = {}): EditColumn => ({
  name, type, kind: kindOf(engine, type), nullable: true, readOnly: false, auto: false, hasDefault: false, ...patch
})

const infoOf = (engine: SqlEngine, types: { id: string; name: string; credit: string }): EditInfo => ({
  schema: engine === 'sqlite' ? 'main' : 'dbo', table: 'Customers', key: ['CustomerId'],
  columns: [
    col(engine, 'CustomerId', types.id, { nullable: false, auto: true, hasDefault: true }),
    col(engine, 'Full Name', types.name, { nullable: false }),
    col(engine, 'CreditLimit', types.credit)
  ]
})

const TYPES = { id: 'int', name: 'varchar(40)', credit: 'decimal(10,2)' }
const update: DbChange = { kind: 'update', key: { CustomerId: 4 }, set: { 'Full Name': "O'Brien", CreditLimit: '100.5' } }

describe('identifier quoting', () => {
  it('quotes per dialect and doubles the closing character', () => {
    expect(quoteIdent('sqlserver', 'a]b')).toBe('[a]]b]')
    expect(quoteIdent('postgres', 'a"b')).toBe('"a""b"')
    expect(quoteIdent('mysql', 'a`b')).toBe('`a``b`')
    expect(quoteIdent('sqlite', 'a"b')).toBe('"a""b"')
    expect(quoteTable('sqlserver', 'dbo', 'T')).toBe('[dbo].[T]')
    expect(quoteTable('sqlite', 'main', 'T')).toBe('"T"')
  })
})

describe('buildStatements', () => {
  it('writes a parameterised UPDATE for each dialect, keyed on the primary key', () => {
    expect(buildStatements('sqlserver', infoOf('sqlserver', TYPES), [update])[0]).toEqual({
      sql: 'UPDATE [dbo].[Customers] SET [Full Name] = @p1, [CreditLimit] = @p2 WHERE [CustomerId] = @p3', params: ["O'Brien", '100.5', 4], change: 0
    })
    expect(buildStatements('postgres', infoOf('postgres', TYPES), [update])[0].sql).toBe('UPDATE "dbo"."Customers" SET "Full Name" = $1, "CreditLimit" = $2 WHERE "CustomerId" = $3')
    expect(buildStatements('mysql', infoOf('mysql', TYPES), [update])[0].sql).toBe('UPDATE `dbo`.`Customers` SET `Full Name` = ?, `CreditLimit` = ? WHERE `CustomerId` = ?')
    expect(buildStatements('sqlite', infoOf('sqlite', TYPES), [update])[0].sql).toBe('UPDATE "Customers" SET "Full Name" = ?, "CreditLimit" = ? WHERE "CustomerId" = ?')
  })

  it('never puts a value into the statement text', () => {
    const hostile: DbChange = { kind: 'update', key: { CustomerId: 1 }, set: { 'Full Name': "x'; DROP TABLE Customers; --" } }
    for (const engine of ['sqlserver', 'postgres', 'mysql', 'sqlite'] as const) {
      const [statement] = buildStatements(engine, infoOf(engine, TYPES), [hostile])
      expect(statement.sql).not.toContain('DROP')
      expect(statement.params).toContain("x'; DROP TABLE Customers; --")
    }
  })

  it('writes INSERT with only the given columns and DEFAULT VALUES when none are given', () => {
    const info = infoOf('sqlserver', TYPES)
    const insert: DbChange = { kind: 'insert', values: { 'Full Name': 'Mariam', CreditLimit: null } }
    expect(buildStatements('sqlserver', info, [insert])[0]).toMatchObject({ sql: 'INSERT INTO [dbo].[Customers] ([Full Name], [CreditLimit]) VALUES (@p1, @p2)', params: ['Mariam', null] })
    const optional: EditInfo = { ...info, columns: info.columns.map((c) => (c.name === 'Full Name' ? { ...c, nullable: true } : c)) }
    expect(buildStatements('sqlserver', optional, [{ kind: 'insert', values: {} }])[0].sql).toBe('INSERT INTO [dbo].[Customers] DEFAULT VALUES')
    expect(buildStatements('mysql', infoOf('mysql', { ...TYPES }), [{ kind: 'insert', values: { 'Full Name': 'a' } }])[0].sql).toBe('INSERT INTO `dbo`.`Customers` (`Full Name`) VALUES (?)')
    const noneMysql: EditInfo = { ...infoOf('mysql', TYPES), columns: [col('mysql', 'id', 'int', { auto: true })], key: ['id'] }
    expect(buildStatements('mysql', noneMysql, [{ kind: 'insert', values: {} }])[0].sql).toBe('INSERT INTO `dbo`.`Customers` () VALUES ()')
  })

  it('writes DELETE keyed on every key column', () => {
    const info: EditInfo = { ...infoOf('postgres', TYPES), key: ['CustomerId', 'Full Name'] }
    expect(buildStatements('postgres', info, [{ kind: 'delete', key: { CustomerId: 4, 'Full Name': 'Omar' } }])[0]).toMatchObject({
      sql: 'DELETE FROM "dbo"."Customers" WHERE "CustomerId" = $1 AND "Full Name" = $2', params: [4, 'Omar']
    })
  })

  it('refuses a key that is missing a column, has a NULL or names another column', () => {
    const info: EditInfo = { ...infoOf('sqlite', TYPES), key: ['CustomerId', 'Full Name'] }
    expect(() => buildStatements('sqlite', info, [{ kind: 'delete', key: { CustomerId: 4 } }])).toThrow(/every key column/)
    expect(() => buildStatements('sqlite', infoOf('sqlite', TYPES), [{ kind: 'delete', key: { CustomerId: null } }])).toThrow(/cannot identify/)
    expect(() => buildStatements('sqlite', infoOf('sqlite', TYPES), [{ kind: 'delete', key: { Nope: 1 } }])).toThrow(/every key column/)
    expect(() => buildStatements('sqlite', { ...infoOf('sqlite', TYPES), key: [], reason: 'No key.' }, [{ kind: 'delete', key: { CustomerId: 1 } }])).toThrow('No key.')
  })

  it('refuses unknown columns, generated columns, invalid values and a missing required column, naming the change', () => {
    const info = infoOf('sqlserver', TYPES)
    expect(() => buildStatements('sqlserver', info, [{ kind: 'update', key: { CustomerId: 1 }, set: { Nope: 1 } }])).toThrow(/no column named Nope/)
    const computed: EditInfo = { ...info, columns: [...info.columns, col('sqlserver', 'Total', 'int', { readOnly: true })] }
    expect(() => buildStatements('sqlserver', computed, [{ kind: 'update', key: { CustomerId: 1 }, set: { Total: 1 } }])).toThrow(/generated/)
    expect(() => buildStatements('sqlserver', info, [update, { kind: 'update', key: { CustomerId: 1 }, set: { CreditLimit: 'abc' } }])).toThrow(expect.objectContaining({ index: 1 }))
    expect(() => buildStatements('sqlserver', info, [{ kind: 'insert', values: { CreditLimit: '1' } }])).toThrow(/Full Name is required/)
    expect(() => buildStatements('sqlserver', info, [{ kind: 'update', key: { CustomerId: 1 }, set: { 'Full Name': null } }])).toThrow(/cannot be NULL/)
  })

  it('refuses a key value of the wrong type', () => {
    expect(() => buildStatements('sqlserver', infoOf('sqlserver', TYPES), [{ kind: 'delete', key: { CustomerId: '1 OR 1=1' } }])).toThrow(/whole number/)
  })
})

describe('previewStatement', () => {
  it('writes the values in place for display, with each dialect literal rules', () => {
    expect(previewStatement('sqlserver', infoOf('sqlserver', TYPES), update)).toBe("UPDATE [dbo].[Customers] SET [Full Name] = N'O''Brien', [CreditLimit] = N'100.5' WHERE [CustomerId] = 4;")
    expect(previewStatement('postgres', infoOf('postgres', TYPES), { kind: 'delete', key: { CustomerId: 4 } })).toBe('DELETE FROM "dbo"."Customers" WHERE "CustomerId" = 4;')
    expect(previewStatement('mysql', infoOf('mysql', TYPES), { kind: 'update', key: { CustomerId: 4 }, set: { 'Full Name': 'a\\b' } })).toContain("'a\\\\b'")
    expect(previewStatement('sqlite', infoOf('sqlite', TYPES), { kind: 'update', key: { CustomerId: 4 }, set: { CreditLimit: null } })).toContain('"CreditLimit" = NULL')
  })
})

describe('isSingleTableSelect', () => {
  it('accepts one table with filters and ordering', () => {
    for (const sql of ['SELECT * FROM orders', 'select id, customer from orders where total > 5 order by id limit 10;', 'SELECT * FROM dbo.Customers c WHERE c.Id = 1',
      'SELECT TOP 10 * FROM [dbo].[Customers]', "SELECT * FROM t WHERE name = 'a, b' -- from x"]) expect(isSingleTableSelect(sql), sql).toBe(true)
  })

  it('refuses anything that can repeat, merge or compute rows', () => {
    for (const sql of ['SELECT * FROM a JOIN b ON a.id = b.id', 'SELECT * FROM a, b', 'SELECT * FROM a UNION SELECT * FROM b', 'SELECT DISTINCT x FROM a', 'SELECT x, count(*) FROM a GROUP BY x',
      'SELECT * FROM (SELECT * FROM a) s', 'WITH c AS (SELECT 1) SELECT * FROM c', 'UPDATE a SET x = 1', 'SELECT 1', 'SELECT * FROM a; DELETE FROM a', 'SELECT * INTO b FROM a']) expect(isSingleTableSelect(sql), sql).toBe(false)
  })
})
