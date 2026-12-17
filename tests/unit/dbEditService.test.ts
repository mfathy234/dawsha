import { mkdtempSync, rmSync } from 'node:fs'
import { DatabaseSync } from 'node:sqlite'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { ConnectionStore, type Cipher } from '../../src/main/db/connectionStore'
import { createDbService } from '../../src/main/db/dbService'
import { createHost } from '../../src/main/db/host'
import { QueryHistory } from '../../src/main/db/queryHistory'
import { SavedQueries } from '../../src/main/db/queryStore'
import { buildInfo, readMysql, readPostgres, readSqlServer } from '../../src/main/db/editMeta'
import type { createHostClient } from '../../src/main/db/hostClient'
import type { DbConnectionInput } from '../../src/shared/dbConnections'

const cipher: Cipher = { encryptString: (v) => Buffer.from(v), decryptString: (v) => v.toString() }
let dir: string
let file: string
let host: ReturnType<typeof createHost>

const directHost = (): ReturnType<typeof createHostClient> => ({
  call: async (request) => host.handle({ ...request, id: 1 } as never), cancel() {}, dispose() {}, running: false
}) as ReturnType<typeof createHostClient>

const input = (patch: Partial<DbConnectionInput> = {}): DbConnectionInput => ({
  name: 'Local file', engine: 'sqlite', mode: 'details', host: '', port: 0, database: '', file,
  auth: 'password', user: '', password: '', connectionString: '', ssl: false, readOnly: false, ...patch
})

const service = () => createDbService({
  store: new ConnectionStore(join(dir, 'connections.json'), cipher), host: directHost(), history: new QueryHistory(join(dir, 'history.json'), 60_000),
  saved: new SavedQueries(join(dir, 'saved.json')),
  listeningPorts: async () => [], containers: async () => []
})

const read = (sql: string) => {
  const db = new DatabaseSync(file, { readOnly: true })
  try { return db.prepare(sql).all() as Record<string, unknown>[] } finally { db.close() }
}

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'dawsha-dbedit-'))
  file = join(dir, 'store.db')
  const db = new DatabaseSync(file)
  db.exec(`CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT NOT NULL, email VARCHAR(30) UNIQUE, credit DECIMAL(10,2), active BOOLEAN DEFAULT 1, born DATE);
    CREATE TABLE pairs (a INTEGER NOT NULL, b TEXT NOT NULL, note TEXT, PRIMARY KEY (a, b));
    CREATE TABLE loose (x TEXT, y TEXT);
    CREATE VIEW v AS SELECT * FROM people;
    INSERT INTO people (name, email, credit) VALUES ('Hannah', 'h@x.example', 5000), ('Omar', 'o@x.example', 25000.5), ('Priya', NULL, NULL);
    INSERT INTO pairs VALUES (1, 'a', 'n1'), (1, 'b', 'n2');
    INSERT INTO loose VALUES ('1', '2')`)
  db.close()
  host = createHost()
})
afterEach(async () => { await host.closeAll(); rmSync(dir, { recursive: true, force: true }) })

async function connect() {
  const svc = service()
  const saved = await svc.save(input())
  if (!saved.ok) throw new Error(saved.error)
  return { svc, id: saved.info.id }
}

describe('editInfo on SQLite', () => {
  it('reads kinds, the primary key and which columns the database fills in', async () => {
    const { svc, id } = await connect()
    const out = await svc.editInfo(id, 'main', 'people')
    if (!out.ok) throw new Error(out.error)
    expect(out.info.key).toEqual(['id'])
    expect(out.info.columns.map((c) => [c.name, c.kind])).toEqual([['id', 'int'], ['name', 'text'], ['email', 'text'], ['credit', 'decimal'], ['active', 'bool'], ['born', 'date']])
    expect(out.info.columns[0]).toMatchObject({ auto: true, nullable: false })
    expect(out.info.columns[4]).toMatchObject({ hasDefault: true })
  })

  it('uses every column of a composite key, and says why a view or a keyless table is read only', async () => {
    const { svc, id } = await connect()
    expect(await svc.editInfo(id, 'main', 'pairs')).toMatchObject({ ok: true, info: { key: ['a', 'b'] } })
    expect(await svc.editInfo(id, 'main', 'loose')).toMatchObject({ ok: true, info: { key: [], reason: expect.stringContaining('no primary key') } })
    expect(await svc.editInfo(id, 'main', 'v')).toMatchObject({ ok: true, info: { key: [], reason: expect.stringContaining('view') } })
  })
})

describe('apply on SQLite', () => {
  it('updates cells, sets NULL and reads back what was saved', async () => {
    const { svc, id } = await connect()
    const out = await svc.apply(id, 'main', 'people', [
      { kind: 'update', key: { id: 1 }, set: { name: "Hannah O'Becker", credit: '6000.25' } }, { kind: 'update', key: { id: 2 }, set: { email: null, active: false } }
    ])
    expect(out).toEqual({ ok: true, applied: 2 })
    expect(read('SELECT name, credit FROM people WHERE id = 1')[0]).toEqual({ name: "Hannah O'Becker", credit: 6000.25 })
    expect(read('SELECT email, active FROM people WHERE id = 2')[0]).toEqual({ email: null, active: 0 })
  })

  it('adds a row, leaving the columns that were not given to their defaults', async () => {
    const { svc, id } = await connect()
    expect(await svc.apply(id, 'main', 'people', [{ kind: 'insert', values: { name: 'Mariam' } }])).toEqual({ ok: true, applied: 1 })
    expect(read("SELECT id, active FROM people WHERE name = 'Mariam'")[0]).toEqual({ id: 4, active: 1 })
  })

  it('deletes by key, using every key column', async () => {
    const { svc, id } = await connect()
    expect(await svc.apply(id, 'main', 'pairs', [{ kind: 'delete', key: { a: 1, b: 'a' } }])).toEqual({ ok: true, applied: 1 })
    expect(read('SELECT b FROM pairs')).toEqual([{ b: 'b' }])
  })

  it('keeps nothing when one change fails, and returns the server message and the change that failed', async () => {
    const { svc, id } = await connect()
    const out = await svc.apply(id, 'main', 'people', [
      { kind: 'update', key: { id: 1 }, set: { name: 'Changed' } }, { kind: 'update', key: { id: 3 }, set: { email: 'h@x.example' } }
    ])
    expect(out).toMatchObject({ ok: false, failedIndex: 1, error: expect.stringContaining('UNIQUE constraint failed') })
    expect(read('SELECT name FROM people WHERE id = 1')[0]).toEqual({ name: 'Hannah' })
  })

  it('rolls back when the row to change is gone', async () => {
    const { svc, id } = await connect()
    const out = await svc.apply(id, 'main', 'people', [{ kind: 'insert', values: { name: 'Zed' } }, { kind: 'delete', key: { id: 99 } }])
    expect(out).toMatchObject({ ok: false, failedIndex: 1, error: expect.stringContaining('0 rows instead of one') })
    expect(read("SELECT id FROM people WHERE name = 'Zed'")).toEqual([])
  })

  it('refuses invalid values, a keyless table, a view, a read only connection and malformed input', async () => {
    const { svc, id } = await connect()
    expect(await svc.apply(id, 'main', 'people', [{ kind: 'update', key: { id: 1 }, set: { credit: '12.345' } }])).toMatchObject({ ok: false, failedIndex: 0, error: expect.stringContaining('2 decimals') })
    expect(await svc.apply(id, 'main', 'people', [{ kind: 'insert', values: { email: 'a@x' } }])).toMatchObject({ ok: false, error: expect.stringContaining('name is required') })
    expect(await svc.apply(id, 'main', 'loose', [{ kind: 'delete', key: { x: '1' } }])).toMatchObject({ ok: false, error: expect.stringContaining('no primary key') })
    expect(await svc.apply(id, 'main', 'v', [{ kind: 'delete', key: { id: 1 } }])).toMatchObject({ ok: false, error: expect.stringContaining('view') })
    expect(await svc.apply(id, 'main', 'people', 'DROP TABLE people')).toMatchObject({ ok: false })
    expect(await svc.apply(id, 'main', 'people; DROP TABLE people', [{ kind: 'delete', key: { id: 1 } }])).toMatchObject({ ok: false })
    expect(read('SELECT count(*) AS n FROM people')[0]).toEqual({ n: 3 })

    const guarded = await svc.save(input({ name: 'Guarded', readOnly: true }))
    if (!guarded.ok) throw new Error(guarded.error)
    expect(await svc.apply(guarded.info.id, 'main', 'people', [{ kind: 'delete', key: { id: 1 } }])).toMatchObject({ ok: false, code: 'read-only' })
  })

  it('refuses a hostile value as a value, never as SQL', async () => {
    const { svc, id } = await connect()
    expect(await svc.apply(id, 'main', 'people', [{ kind: 'update', key: { id: 1 }, set: { name: "x'; DROP TABLE people; --" } }])).toEqual({ ok: true, applied: 1 })
    expect(read('SELECT name FROM people WHERE id = 1')[0]).toEqual({ name: "x'; DROP TABLE people; --" })
    expect(await svc.apply(id, 'main', 'people', [{ kind: 'delete', key: { id: '1 OR 1=1' } }])).toMatchObject({ ok: false })
    expect(read('SELECT count(*) AS n FROM people')[0]).toEqual({ n: 3 })
  })
})

describe('where a query result came from', () => {
  it('reports the table when a plain SELECT reads one table, with computed columns left out', async () => {
    const { svc, id } = await connect()
    const out = await svc.query(id, 'SELECT id, name AS who, upper(name) FROM people WHERE id < 3', false)
    expect(out).toMatchObject({ ok: true, result: { origin: { schema: 'main', table: 'people', columns: ['id', 'name', null] } } })
  })

  it('reports nothing for a join, a union, a GROUP BY, a constant or an edit of the SQL text', async () => {
    const { svc, id } = await connect()
    for (const sql of ['SELECT p.id FROM people p JOIN pairs q ON q.a = p.id', 'SELECT id FROM people UNION SELECT a FROM pairs', 'SELECT name, count(*) FROM people GROUP BY name', 'SELECT 1', 'SELECT DISTINCT name FROM people']) {
      const out = await svc.query(id, sql, false)
      expect(out, sql).toMatchObject({ ok: true })
      expect(out.ok && out.result.origin, sql).toBeUndefined()
    }
  })
})

describe('catalog readers for the server engines', () => {
  it('maps PostgreSQL rows to kinds, lengths, defaults and the key', async () => {
    const answers = [
      [['r']],
      [['id', 'integer', 'NO', null, 32, 0, true, 'NO', null, 'NEVER'], ['name', 'character varying', 'NO', 40, null, null, false, 'NO', null, 'NEVER'],
        ['credit', 'numeric', 'YES', null, 10, 2, false, 'NO', null, 'NEVER'], ['code', 'integer', 'NO', null, 32, 0, false, 'YES', 'ALWAYS', 'NEVER']],
      [['people_pkey', true, 'id']]
    ]
    const info = await readPostgres(async () => answers.shift() as unknown[][], 'public', 'people')
    expect(info.key).toEqual(['id'])
    expect(info.columns.map((c) => c.type)).toEqual(['integer', 'character varying(40)', 'numeric(10,2)', 'integer'])
    expect(info.columns[3]).toMatchObject({ readOnly: true, auto: true })
  })

  it('maps MySQL rows and ignores a prefix index', async () => {
    const answers = [
      [['BASE TABLE']],
      [['id', 'int unsigned', 'NO', 0, 'auto_increment'], ['name', 'varchar(40)', 'NO', 0, ''], ['flag', 'tinyint(1)', 'YES', 0, ''], ['d', 'int', 'YES', 1, 'DEFAULT_GENERATED'], ['g', 'int', 'YES', 0, 'STORED GENERATED'], ['v', 'int', 'YES', 0, 'VIRTUAL GENERATED']],
      [['PRIMARY', 'id', null], ['ux_name', 'name', 10]]
    ]
    const info = await readMysql(async () => answers.shift() as unknown[][], 'shop', 'people')
    expect(info).toMatchObject({ key: ['id'] })
    expect(info.columns.map((c) => c.kind)).toEqual(['int', 'text', 'bool', 'int', 'int', 'int'])
    expect(info.columns[0]).toMatchObject({ auto: true })
    expect(info.columns.map((c) => c.readOnly)).toEqual([false, false, false, false, true, true])
  })

  it('maps SQL Server rows and marks identity, computed and rowversion columns read only', async () => {
    const answers = [
      [['U']],
      [['CustomerId', 'int', 0, 4, 10, 0, 0, 1, 0], ['FullName', 'nvarchar', 0, 240, 0, 0, 0, 0, 0], ['CreditLimit', 'decimal', 1, 9, 10, 2, 0, 0, 0], ['RowVer', 'timestamp', 0, 8, 0, 0, 0, 0, 1]],
      [['PK_Customers', true, 'CustomerId']]
    ]
    const info = await readSqlServer(async () => answers.shift() as unknown[][], 'dbo', 'Customers')
    expect(info.columns.map((c) => c.type)).toEqual(['int', 'nvarchar(240)', 'decimal(10,2)', 'timestamp'])
    expect(info.columns[0]).toMatchObject({ readOnly: true, auto: true })
    expect(info.columns[3]).toMatchObject({ kind: 'other', readOnly: true })
    expect(info.key).toEqual(['CustomerId'])
  })

  it('falls back to a unique key of NOT NULL columns and refuses keys made of floats or nullable columns', () => {
    const cols = [
      { name: 'a', type: 'float', nullable: false, hasDefault: false, auto: false, readOnly: false },
      { name: 'b', type: 'text', nullable: true, hasDefault: false, auto: false, readOnly: false },
      { name: 'c', type: 'text', nullable: false, hasDefault: false, auto: false, readOnly: false }
    ]
    const info = buildInfo('postgres', 'public', 't', true, cols, [
      { index: 'pk', primary: true, column: 'a' }, { index: 'ub', primary: false, column: 'b' }, { index: 'uc', primary: false, column: 'c' }
    ])
    expect(info.key).toEqual(['c'])
    expect(buildInfo('postgres', 'public', 't', true, cols, [{ index: 'ub', primary: false, column: 'b' }]).key).toEqual([])
  })
})
