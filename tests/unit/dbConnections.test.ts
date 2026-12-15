import { describe, expect, it } from 'vitest'
import {
  cellOf, formatDuration, infoOf, isWriteStatement, parseConnectionString, previewSql, resolveConnection, toCsv,
  validateConnectionInput, type DbConnectionInput
} from '../../src/shared/dbConnections'

const input = (patch: Partial<DbConnectionInput> = {}): DbConnectionInput => ({
  name: 'Store', engine: 'postgres', mode: 'details', host: 'localhost', port: 5432, database: 'store', file: '',
  auth: 'password', user: 'dev', password: 'secret', connectionString: '', ssl: false, readOnly: true, ...patch
})

describe('parseConnectionString', () => {
  it('reads a PostgreSQL url with credentials and ssl', () => {
    expect(parseConnectionString('postgres', 'postgresql://dev:p%40ss@db.example.com:6543/orders?sslmode=require')).toMatchObject({
      host: 'db.example.com', port: 6543, database: 'orders', user: 'dev', password: 'p@ss', ssl: true
    })
  })

  it('falls back to the default port', () => {
    expect(parseConnectionString('mysql', 'mysql://localhost/shop')).toMatchObject({ host: 'localhost', port: 3306, database: 'shop' })
    expect(parseConnectionString('mongodb', 'mongodb://localhost/events')).toMatchObject({ port: 27017 })
  })

  it('takes the first host of a MongoDB replica set and secures srv', () => {
    expect(parseConnectionString('mongodb', 'mongodb+srv://u:p@cluster0.example.net/app')).toMatchObject({ host: 'cluster0.example.net', ssl: true })
    expect(parseConnectionString('mongodb', 'mongodb://a:27018,b:27019/app')).toMatchObject({ host: 'a', port: 27018 })
  })

  it('reads an ADO.NET SQL Server string with a comma port and Windows auth', () => {
    expect(parseConnectionString('sqlserver', 'Server=localhost,1444;Database=store;Trusted_Connection=True;Encrypt=true')).toMatchObject({
      host: 'localhost', port: 1444, database: 'store', auth: 'windows', ssl: true
    })
    expect(parseConnectionString('sqlserver', 'Server=tcp:db.local;Initial Catalog=x;User Id=sa;Password=a=b;')).toMatchObject({
      host: 'db.local', port: 1433, user: 'sa', password: 'a=b', auth: 'password'
    })
  })

  it('reads an IPv6 host', () => {
    expect(parseConnectionString('postgres', 'postgres://[::1]:5433/x')).toMatchObject({ host: '::1', port: 5433 })
  })

  it('reads a SQLite data source or bare path', () => {
    expect(parseConnectionString('sqlite', 'Data Source=/tmp/store.db;Mode=ReadOnly').file).toBe('/tmp/store.db')
    expect(parseConnectionString('sqlite', '/tmp/store.db').file).toBe('/tmp/store.db')
  })

  it('explains a wrong scheme, an empty string and a missing server', () => {
    expect(() => parseConnectionString('postgres', 'mysql://localhost/x')).toThrow(/not a PostgreSQL connection string/)
    expect(() => parseConnectionString('mysql', '  ')).toThrow(/Paste/)
    expect(() => parseConnectionString('sqlserver', 'Database=x')).toThrow(/no server/)
  })
})

describe('validateConnectionInput', () => {
  it('rejects bad types before anything is stored', () => {
    expect(validateConnectionInput(null).ok).toBe(false)
    expect(validateConnectionInput({ ...input(), engine: 'oracle' }).ok).toBe(false)
    expect(validateConnectionInput({ ...input(), name: '' }).ok).toBe(false)
    expect(validateConnectionInput({ ...input(), name: 'x'.repeat(45) }).ok).toBe(false)
    expect(validateConnectionInput({ ...input(), host: 5 }).ok).toBe(false)
    expect(validateConnectionInput({ ...input(), id: '../x' }).ok).toBe(false)
  })

  it('keeps read only on unless it is explicitly turned off and ignores windows auth outside SQL Server', () => {
    const base = { ...input(), readOnly: undefined, auth: 'windows' }
    const result = validateConnectionInput(base)
    expect(result.ok && result.value.readOnly).toBe(true)
    expect(result.ok && result.value.auth).toBe('password')
  })
})

describe('resolveConnection', () => {
  it('accepts a normal connection', () => {
    expect(resolveConnection(input()).ok).toBe(true)
  })

  it('checks host, port and database', () => {
    expect(resolveConnection(input({ host: 'bad host!' }))).toMatchObject({ ok: false })
    expect(resolveConnection(input({ port: 70000 }))).toMatchObject({ ok: false })
    expect(resolveConnection(input({ database: '' }))).toMatchObject({ ok: false, error: 'Enter the database name.' })
    expect(resolveConnection(input({ database: 'a;drop' }))).toMatchObject({ ok: false })
  })

  it('needs a full path for SQLite', () => {
    expect(resolveConnection(input({ engine: 'sqlite', file: 'store.db' }))).toMatchObject({ ok: false })
    expect(resolveConnection(input({ engine: 'sqlite', file: '/tmp/store.db' }))).toMatchObject({ ok: true })
  })

  it('needs the Windows account for Windows authentication', () => {
    expect(resolveConnection(input({ engine: 'sqlserver', auth: 'windows', user: '' }))).toMatchObject({ ok: false })
    expect(resolveConnection(input({ engine: 'sqlserver', auth: 'windows', user: 'CORP\\me' }))).toMatchObject({ ok: true })
  })

  it('fills the fields from a pasted string and keeps the string only for MongoDB', () => {
    const pg = resolveConnection(input({ mode: 'string', connectionString: 'postgres://u:p@h:5440/d', host: '', port: 0, database: '' }))
    expect(pg).toMatchObject({ ok: true, value: { host: 'h', port: 5440, database: 'd', user: 'u', password: 'p', connectionString: '' } })
    const mongo = resolveConnection(input({ engine: 'mongodb', mode: 'string', connectionString: 'mongodb://h/d?replicaSet=rs' }))
    expect(mongo).toMatchObject({ ok: true, value: { connectionString: 'mongodb://h/d?replicaSet=rs' } })
  })

  it('never puts the password in the info the renderer sees', () => {
    const resolved = resolveConnection(input())
    if (!resolved.ok) throw new Error('unreachable')
    const info = infoOf('abc12345', input(), resolved.value)
    expect(JSON.stringify(info)).not.toContain('secret')
    expect(info.address).toBe('localhost:5432')
  })
})

describe('isWriteStatement', () => {
  it.each([
    'SELECT * FROM orders', '  select 1;', 'WITH t AS (SELECT 1) SELECT * FROM t', 'EXPLAIN SELECT 1', 'SHOW TABLES',
    'DESCRIBE orders', 'PRAGMA table_info(orders)', '-- DELETE FROM x\nSELECT 1', "SELECT 'DROP TABLE x'", 'SELECT create_time FROM t',
    '/* update */ SELECT 1', 'SELECT 1;', '', '   '
  ])('lets %j through', (sql) => expect(isWriteStatement(sql)).toBe(false))

  it.each([
    'INSERT INTO t VALUES (1)', 'update t set a = 1', 'DELETE FROM t', 'DROP TABLE t', 'TRUNCATE t', 'CREATE INDEX i ON t(a)',
    'WITH x AS (SELECT 1) DELETE FROM t', 'SELECT * INTO copy FROM t', 'SELECT 1; DROP TABLE t', 'EXEC sp_who', 'CALL refresh()',
    'MERGE INTO t USING s ON 1=1 WHEN MATCHED THEN DELETE', 'PRAGMA journal_mode = DELETE', 'SELECT * FROM t FOR UPDATE',
    '/*!50000 DROP TABLE t */ SELECT 1', 'REPLACE INTO t VALUES (1)', 'VACUUM', 'whatever', 'SELECT $q$x$q$; DELETE FROM t'
  ])('flags %j', (sql) => expect(isWriteStatement(sql)).toBe(true))
})

describe('previewSql', () => {
  it('quotes per engine and caps the rows', () => {
    expect(previewSql('postgres', 'public', 'or"ders')).toBe('SELECT * FROM "public"."or""ders" LIMIT 50')
    expect(previewSql('sqlserver', 'dbo', 'orders', 10)).toBe('SELECT TOP 10 * FROM [dbo].[orders]')
    expect(previewSql('mysql', 'shop', 'orders')).toBe('SELECT * FROM `shop`.`orders` LIMIT 50')
    expect(previewSql('sqlite', 'main', 'orders', 99999)).toBe('SELECT * FROM "orders" LIMIT 1000')
  })
})

describe('cellOf and toCsv', () => {
  it('makes driver values safe to send', () => {
    expect(cellOf(null)).toBeNull()
    expect(cellOf(12n)).toBe('12')
    expect(cellOf(new Date('2026-01-02T03:04:05Z'))).toBe('2026-01-02T03:04:05.000Z')
    expect(cellOf(new Uint8Array(3))).toBe('<binary 3 bytes>')
    expect(cellOf({ a: 1n })).toBe('{"a":"1"}')
    expect(cellOf(NaN)).toBe('NaN')
  })

  it('quotes commas, quotes and line breaks', () => {
    expect(toCsv(['id', 'note'], [[1, 'a,b'], [2, 'say "hi"'], [3, null], [4, 'x\ny']])).toBe('id,note\r\n1,"a,b"\r\n2,"say ""hi"""\r\n3,\r\n4,"x\ny"')
  })

  it('formats durations', () => {
    expect(formatDuration(0.2)).toBe('1 ms')
    expect(formatDuration(12.4)).toBe('12 ms')
    expect(formatDuration(1500)).toBe('1.50 s')
  })
})

describe('read only checks, tightened', () => {
  it.each([
    "SELECT 1 EXEC('DELETE FROM t')", 'SELECT 1; EXEC sp_who', 'EXECUTE sp_who', 'CALL refresh()', 'USE other', 'SELECT 1; SET x = 1', 'DBCC CHECKDB', 'KILL 53',
    'BACKUP DATABASE d TO DISK = 1', 'RESTORE DATABASE d', 'SHUTDOWN', 'DENY SELECT ON t TO u', "SELECT 'it\\'s'; DELETE FROM t -- '", 'PRAGMA journal_mode(WAL)', 'PRAGMA writable_schema = 1', "SELECT 1 AS [a']; DROP TABLE t; --'"
  ])('treats %s as a write', (sql) => {
    expect(isWriteStatement(sql)).toBe(true)
  })

  it('still lets plain reads through', () => {
    expect(isWriteStatement('SELECT * FROM users WHERE name = \'a\'')).toBe(false)
    expect(isWriteStatement('PRAGMA table_info')).toBe(false)
    expect(isWriteStatement('SELECT [order id], [name] FROM [dbo].[orders]')).toBe(false)
  })
})
