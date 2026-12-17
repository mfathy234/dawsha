import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { DatabaseSync } from 'node:sqlite'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { ConnectionStore, type Cipher } from '../../src/main/db/connectionStore'
import { createDbService } from '../../src/main/db/dbService'
import { createHost } from '../../src/main/db/host'
import { QueryHistory } from '../../src/main/db/queryHistory'
import { SAVED_NAME_CHARS, SAVED_PER_CONNECTION, SavedQueries } from '../../src/main/db/queryStore'
import type { createHostClient } from '../../src/main/db/hostClient'
import { explainSql, type DbConnectionInput } from '../../src/shared/dbConnections'

describe('explainSql', () => {
  it('wraps a single SELECT for each engine without running it', () => {
    expect(explainSql('postgres', 'select * from t;')).toEqual({ ok: true, sql: 'EXPLAIN (FORMAT TEXT) select * from t' })
    expect(explainSql('mysql', '  SELECT 1  ')).toEqual({ ok: true, sql: 'EXPLAIN SELECT 1' })
    expect(explainSql('sqlite', 'WITH a AS (SELECT 1) SELECT * FROM a')).toEqual({ ok: true, sql: 'EXPLAIN QUERY PLAN WITH a AS (SELECT 1) SELECT * FROM a' })
    expect(explainSql('sqlserver', 'SELECT TOP 1 * FROM t;')).toEqual({ ok: true, sql: 'SELECT TOP 1 * FROM t' })
    expect(explainSql('postgres', "select ';' as x")).toMatchObject({ ok: true })
    expect(explainSql('postgres', '-- note\nselect 1')).toMatchObject({ ok: true })
  })

  it('refuses writes, several statements, EXPLAIN itself and MongoDB', () => {
    for (const sql of ['DELETE FROM t', 'UPDATE t SET a = 1', 'DROP TABLE t', 'SELECT 1; DROP TABLE t', 'WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d',
      'SELECT * INTO copy FROM t', 'EXPLAIN SELECT 1', 'PRAGMA table_info(t)', 'EXEC sp_who', '', '   ;']) {
      expect(explainSql('postgres', sql).ok, sql).toBe(false)
    }
    expect(explainSql('mongodb', 'SELECT 1')).toMatchObject({ ok: false })
  })
})

const cipher: Cipher = { encryptString: (v) => Buffer.from(v), decryptString: (v) => v.toString() }
let dir: string
let dbFile: string
let host: ReturnType<typeof createHost>
const directHost = (): ReturnType<typeof createHostClient> => ({
  call: async (request) => host.handle({ ...request, id: 1 } as never), cancel() {}, dispose() {}, running: false
}) as ReturnType<typeof createHostClient>
const input = (): DbConnectionInput => ({
  name: 'Local file', engine: 'sqlite', mode: 'details', host: '', port: 0, database: '', file: dbFile,
  auth: 'password', user: '', password: '', connectionString: '', ssl: false, readOnly: false
})
const service = () => createDbService({
  store: new ConnectionStore(join(dir, 'connections.json'), cipher), host: directHost(),
  history: new QueryHistory(join(dir, 'history.json'), 60_000), saved: new SavedQueries(join(dir, 'saved.json')),
  listeningPorts: async () => [], containers: async () => []
})
const saveConnection = async (svc: ReturnType<typeof service>): Promise<string> => {
  const saved = await svc.save(input())
  if (!saved.ok) throw new Error(saved.error)
  return saved.info.id
}

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'dawsha-dbexp-'))
  dbFile = join(dir, 'store.db')
  const db = new DatabaseSync(dbFile)
  db.exec('CREATE TABLE orders (id INTEGER PRIMARY KEY, customer TEXT); INSERT INTO orders (customer) VALUES (\'a\'), (\'b\');')
  db.close()
  host = createHost()
})
afterEach(async () => { await host.closeAll(); rmSync(dir, { recursive: true, force: true }) })

describe('explain through the service (SQLite)', () => {
  it('returns a plan and never executes the statement', async () => {
    const svc = service()
    const id = await saveConnection(svc)
    const out = await svc.explain(id, 'SELECT * FROM orders WHERE id = 1')
    expect(out).toMatchObject({ ok: true })
    if (out.ok) expect(out.plan).toMatch(/SEARCH|SCAN/i)
    const refused = await svc.explain(id, 'DELETE FROM orders')
    expect(refused).toMatchObject({ ok: false })
    const rows = await svc.query(id, 'SELECT count(*) AS n FROM orders', false)
    expect(rows).toMatchObject({ ok: true, result: { rows: [[2]] } })
    expect(await svc.history(id)).toHaveLength(1)
  })

  it('checks its arguments', async () => {
    const svc = service()
    const id = await saveConnection(svc)
    expect(await svc.explain('nope', 'SELECT 1')).toMatchObject({ ok: false })
    expect(await svc.explain(id, '')).toMatchObject({ ok: false })
    expect(await svc.explain(id, 5)).toMatchObject({ ok: false })
    expect(await svc.explain(id, 'SELECT 1\0')).toMatchObject({ ok: false })
    expect(await svc.explain(id, 'SELECT * FROM missing_table')).toMatchObject({ ok: false })
  })
})

describe('SavedQueries', () => {
  const file = (): string => join(dir, 'saved.json')

  it('keeps every write when saves overlap', async () => {
    const store = new SavedQueries(file(), undefined, () => 5)
    const results = await Promise.all(['a', 'b', 'c', 'd', 'e'].map((name) => store.save('c1', name, `SELECT '${name}'`)))
    expect(results.every((result) => result.ok)).toBe(true)
    expect((await new SavedQueries(file()).list('c1')).map((q) => q.name)).toEqual(['a', 'b', 'c', 'd', 'e'])
    const first = results[0]
    if (!first.ok) throw new Error('save failed')
    await Promise.all([store.remove('c1', first.query.id), store.save('c1', 'f', 'SELECT 6'), store.forget('c2')])
    expect((await new SavedQueries(file()).list('c1')).map((q) => q.name)).toEqual(['b', 'c', 'd', 'e', 'f'])
  })

  it('saves, lists sorted by name, updates and removes per connection', async () => {
    const store = new SavedQueries(file(), undefined, () => 5)
    const b = await store.save('c1', 'Beta', 'SELECT 2')
    const a = await store.save('c1', 'alpha', 'SELECT 1')
    await store.save('c2', 'Other', 'SELECT 3')
    if (!a.ok || !b.ok) throw new Error('save failed')
    expect((await store.list('c1')).map((q) => q.name)).toEqual(['alpha', 'Beta'])
    expect((await store.list('c2')).map((q) => q.name)).toEqual(['Other'])
    const updated = await store.save('c1', 'Alpha 2', 'SELECT 11', a.query.id)
    expect(updated).toMatchObject({ ok: true, query: { id: a.query.id, name: 'Alpha 2', sql: 'SELECT 11', at: 5 } })
    expect(await store.remove('c1', b.query.id)).toBe(true)
    expect(await store.remove('c1', b.query.id)).toBe(false)
    expect(await store.remove('c2', a.query.id)).toBe(false)
    expect(await store.list('c1')).toHaveLength(1)
  })

  it('persists across instances, atomically, and encrypts when asked', async () => {
    const plain = new SavedQueries(file())
    await plain.save('c1', 'One', 'SELECT 1')
    expect(JSON.parse(readFileSync(file(), 'utf8')).entries).toHaveLength(1)
    expect(await new SavedQueries(file()).list('c1')).toHaveLength(1)
    const secret = new SavedQueries(join(dir, 'secret.json'), cipher)
    await secret.save('c1', 'Two', 'SELECT password FROM users')
    const raw = readFileSync(join(dir, 'secret.json'), 'utf8')
    expect(raw).not.toContain('password')
    expect(await new SavedQueries(join(dir, 'secret.json'), cipher).list('c1')).toHaveLength(1)
  })

  it('refuses bad names, duplicates, empty or huge statements and a full connection', async () => {
    const store = new SavedQueries(file())
    expect(await store.save('c1', '  ', 'SELECT 1')).toMatchObject({ ok: false })
    expect(await store.save('c1', 'x'.repeat(SAVED_NAME_CHARS + 1), 'SELECT 1')).toMatchObject({ ok: false })
    expect(await store.save('c1', 'a\nb', 'SELECT 1')).toMatchObject({ ok: false })
    expect(await store.save('c1', 'n', '   ')).toMatchObject({ ok: false })
    expect(await store.save('c1', 'n', 'x'.repeat(50_001))).toMatchObject({ ok: false })
    expect(await store.save('c1', 'n', 'SELECT 1', 'missing-id')).toMatchObject({ ok: false })
    expect(await store.save('c1', 'n', 'SELECT 1', { bad: 1 })).toMatchObject({ ok: false })
    await store.save('c1', 'Same', 'SELECT 1')
    expect(await store.save('c1', 'same', 'SELECT 2')).toMatchObject({ ok: false, error: expect.stringContaining('already exists') })
    expect(await store.save('c2', 'same', 'SELECT 2')).toMatchObject({ ok: true })
    for (let i = 0; i < SAVED_PER_CONNECTION - 1; i++) await store.save('c1', 'q' + i, 'SELECT ' + i)
    expect(await store.save('c1', 'overflow', 'SELECT 1')).toMatchObject({ ok: false })
  }, 30000)

  it('reports an unreadable file instead of overwriting it', async () => {
    writeFileSync(file(), '{ not json')
    const store = new SavedQueries(file())
    await expect(store.list('c1')).rejects.toThrow(/left untouched/)
    expect(readFileSync(file(), 'utf8')).toBe('{ not json')
  })

  it('forgets a removed connection', async () => {
    const store = new SavedQueries(file())
    await store.save('c1', 'One', 'SELECT 1')
    await store.forget('c1')
    expect(await store.list('c1')).toEqual([])
    expect(await new SavedQueries(file()).list('c1')).toEqual([])
  })
})

describe('saved queries through the service', () => {
  it('lists, saves, updates and removes, and goes away with the connection', async () => {
    const svc = service()
    const id = await saveConnection(svc)
    const first = await svc.savedSave(id, 'Orders', 'SELECT * FROM orders')
    if (!first.ok) throw new Error(first.error)
    expect(await svc.savedList(id)).toMatchObject({ ok: true, queries: [{ name: 'Orders' }] })
    expect(await svc.savedSave(id, 'Orders', 'SELECT 1')).toMatchObject({ ok: false })
    expect(await svc.savedSave(id, 'Orders', 'SELECT 1', first.query.id)).toMatchObject({ ok: true })
    expect(await svc.savedSave('missing', 'x', 'SELECT 1')).toMatchObject({ ok: false })
    expect(await svc.savedList('bad id')).toMatchObject({ ok: false })
    expect(await svc.savedRemove(id, first.query.id)).toEqual({ ok: true, removed: true })
    const second = await svc.savedSave(id, 'Again', 'SELECT 2')
    expect(second.ok).toBe(true)
    await svc.remove(id)
    expect(await svc.savedList(id)).toMatchObject({ ok: true, queries: [] })
  })
})
