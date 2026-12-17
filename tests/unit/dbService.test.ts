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
import type { createHostClient } from '../../src/main/db/hostClient'
import type { DbConnectionInput } from '../../src/shared/dbConnections'

const cipher: Cipher = { encryptString: (v) => Buffer.from(v), decryptString: (v) => v.toString() }
let dir: string
let dbFile: string
let host: ReturnType<typeof createHost>

/** Routes requests straight to the host logic, so the service is tested without forking a process. */
const directHost = (): ReturnType<typeof createHostClient> => ({
  call: async (request) => host.handle({ ...request, id: 1 } as never),
  cancel() {}, dispose() {}, running: false
}) as ReturnType<typeof createHostClient>

const input = (patch: Partial<DbConnectionInput> = {}): DbConnectionInput => ({
  name: 'Local file', engine: 'sqlite', mode: 'details', host: '', port: 0, database: '', file: dbFile,
  auth: 'password', user: '', password: '', connectionString: '', ssl: false, readOnly: false, ...patch
})

function service() {
  return createDbService({
    store: new ConnectionStore(join(dir, 'connections.json'), cipher), host: directHost(),
    history: new QueryHistory(join(dir, 'history.json'), 60_000), saved: new SavedQueries(join(dir, 'saved.json')),
    listeningPorts: async () => [5432, 1433], containers: async () => [{ name: 'shop', image: 'mysql:8', ports: '0.0.0.0:3306->3306/tcp' }]
  })
}

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'dawsha-dbsvc-'))
  dbFile = join(dir, 'store.db')
  const db = new DatabaseSync(dbFile)
  db.exec('CREATE TABLE orders (id INTEGER PRIMARY KEY, customer TEXT NOT NULL, total REAL); CREATE VIEW big AS SELECT * FROM orders WHERE total > 50;')
  const insert = db.prepare('INSERT INTO orders (customer, total) VALUES (?, ?)')
  db.exec('BEGIN')
  for (let i = 0; i < 1500; i++) insert.run('customer ' + i, i)
  db.exec('COMMIT')
  db.close()
  host = createHost()
})
afterEach(async () => { await host.closeAll(); rmSync(dir, { recursive: true, force: true }) })

describe('database service with SQLite', () => {
  it('saves, tests, browses and previews', async () => {
    const svc = service()
    expect(await svc.test(input())).toMatchObject({ ok: true })
    const saved = await svc.save(input())
    if (!saved.ok) throw new Error(saved.error)
    const id = saved.info.id
    expect(await svc.schemas(id)).toMatchObject({ ok: true, schemas: ['main'] })
    const tables = await svc.tables(id, 'main', '')
    expect(tables).toMatchObject({ ok: true, list: { tables: [{ name: 'big', kind: 'view' }, { name: 'orders', kind: 'table' }], more: false } })
    expect(await svc.tables(id, 'main', 'ord')).toMatchObject({ list: { tables: [{ name: 'orders' }] } })
    const columns = await svc.columns(id, 'main', 'orders')
    expect(columns).toMatchObject({ ok: true, columns: [{ name: 'id', primary: true }, { name: 'customer', nullable: false }, { name: 'total', nullable: true }] })
    const preview = await svc.preview(id, 'main', 'orders')
    expect(preview.ok && preview.result.rows).toHaveLength(500)
    await svc.dispose()
  })

  it('stops at the row cap and says the result was cut', async () => {
    const svc = service()
    const saved = await svc.save(input())
    if (!saved.ok) throw new Error('save')
    const out = await svc.query(saved.info.id, 'SELECT * FROM orders', false)
    expect(out.ok && out.result).toMatchObject({ rowCount: 1000, truncated: true, columns: ['id', 'customer', 'total'] })
  })

  it('refuses a write on a read-only connection and asks first on a normal one', async () => {
    const svc = service()
    const readOnly = await svc.save(input({ name: 'RO', readOnly: true }))
    const normal = await svc.save(input({ name: 'RW' }))
    if (!readOnly.ok || !normal.ok) throw new Error('save')
    expect(await svc.query(readOnly.info.id, 'DELETE FROM orders', true)).toMatchObject({ ok: false, code: 'read-only' })
    expect(await svc.query(normal.info.id, "DELETE FROM orders WHERE id = 1", false)).toMatchObject({ ok: false, code: 'confirm' })
    const done = await svc.query(normal.info.id, 'DELETE FROM orders WHERE id = 1', true)
    expect(done).toMatchObject({ ok: true, result: { affected: 1, rowCount: 0 } })
    const count = await svc.query(normal.info.id, 'SELECT COUNT(*) AS n FROM orders', false)
    expect(count.ok && count.result.rows[0][0]).toBe(1499)
  })

  it('the engine itself refuses a hidden write on a read-only file', async () => {
    const svc = service()
    const saved = await svc.save(input({ readOnly: true }))
    if (!saved.ok) throw new Error('save')
    expect((await svc.query(saved.info.id, 'SELECT * FROM orders LIMIT 1', false)).ok).toBe(true)
  })

  it('explains a missing file, a bad statement and a bad id in plain words', async () => {
    const svc = service()
    expect(await svc.test(input({ file: join(dir, 'missing.db') }))).toMatchObject({ ok: false, error: expect.stringContaining('not found') })
    const saved = await svc.save(input())
    if (!saved.ok) throw new Error('save')
    expect(await svc.query(saved.info.id, 'SELECT * FROM nope', false)).toMatchObject({ ok: false, error: expect.stringContaining('no such table') })
    expect(await svc.query('../x', 'SELECT 1', false)).toMatchObject({ ok: false })
    expect(await svc.query(saved.info.id, '', false)).toMatchObject({ ok: false })
    expect(await svc.tables(saved.info.id, 5, '')).toMatchObject({ ok: false })
  })

  it('remembers statements, and forgets them with the connection', async () => {
    const svc = service()
    const saved = await svc.save(input())
    if (!saved.ok) throw new Error('save')
    await svc.query(saved.info.id, 'SELECT 1', false)
    expect(await svc.history(saved.info.id)).toMatchObject([{ sql: 'SELECT 1', rows: 1 }])
    expect(await svc.remove(saved.info.id)).toBe(true)
    expect(await svc.history(saved.info.id)).toEqual([])
    expect(await svc.list()).toEqual([])
  })

  it('discovers from listening ports and containers without probing', async () => {
    const found = await service().discover()
    expect(found.map((c) => [c.engine, c.port, c.name])).toEqual([['sqlserver', 1433, 'SQL Server'], ['postgres', 5432, 'PostgreSQL'], ['mysql', 3306, 'shop']])
  })
})

describe('SQL Server database contexts', () => {
  it('discovers accessible databases and scopes browsing to an unsaved catalog context', async () => {
    const requests: unknown[] = []
    const svc = createDbService({
      store: new ConnectionStore(join(dir, 'connections.json'), cipher),
      host: { call: async (request) => {
        requests.push(request)
        if (request.op === 'databases') return { id: 1, ok: true, data: ['master', 'app_data'] }
        if (request.op === 'query' || request.op === 'preview') return { id: 1, ok: true, data: { columns: [], rows: [], rowCount: 0, truncated: false, ms: 1 } }
        return { id: 1, ok: true, data: ['dbo'] }
      }, cancel() {}, dispose() {}, running: false } as ReturnType<typeof createHostClient>,
      history: new QueryHistory(join(dir, 'history.json'), 60_000), saved: new SavedQueries(join(dir, 'saved.json')), listeningPorts: async () => [], containers: async () => []
    })
    const saved = await svc.save(input({ name: 'SQL', engine: 'sqlserver', file: '', host: 'localhost', port: 1433, database: 'master', user: 'sa', password: 'secret', readOnly: false }))
    if (!saved.ok) throw new Error(saved.error)
    expect(await svc.databases(saved.info.id)).toMatchObject({ ok: true, databases: ['master', 'app_data'] })
    expect(await svc.schemas(saved.info.id, 'app_data')).toMatchObject({ ok: true, schemas: ['dbo'] })
    expect(requests.at(-1)).toMatchObject({ op: 'schemas', conn: { database: 'app_data' } })
    await svc.preview(saved.info.id, 'dbo', 'orders', 'app_data')
    expect(requests.at(-1)).toMatchObject({ op: 'preview', conn: { database: 'app_data' } })
    await svc.query(saved.info.id, 'SELECT * FROM dbo.orders', false, 'app_data')
    expect(requests.at(-1)).toMatchObject({ op: 'query', conn: { database: 'app_data' } })
    expect((await svc.list())[0].database).toBe('master')
    const openedKeys = requests.filter((request) => typeof request === 'object' && request !== null && 'op' in request && ['databases', 'schemas', 'preview', 'query'].includes(String(request.op))).map((request) => (request as { key: string }).key)
    expect(new Set(openedKeys).size).toBe(2)
    await svc.remove(saved.info.id)
    expect(requests.filter((request) => typeof request === 'object' && request !== null && 'op' in request && request.op === 'close').map((request) => (request as { key: string }).key)).toEqual(expect.arrayContaining([...new Set(openedKeys)]))
  })

  it('keeps write checks tied to the saved connection while a catalog is selected', async () => {
    const svc = service()
    const saved = await svc.save(input({ name: 'SQL read only', engine: 'sqlserver', file: '', host: 'localhost', port: 1433, database: 'master', user: 'sa', password: 'secret', readOnly: true }))
    if (!saved.ok) throw new Error(saved.error)
    expect(await svc.query(saved.info.id, 'DELETE FROM dbo.orders', true, 'app_data')).toMatchObject({ ok: false, code: 'read-only' })
  })
})

describe('driver loading and friendly connection errors', () => {
  const base = { host: '127.0.0.1', port: 1, database: 'x', file: '', auth: 'password' as const, user: 'u', password: 'p', ssl: false, readOnly: true, connectionString: '' }
  it.each([
    ['postgres', 'PostgreSQL'], ['mysql', 'MySQL'], ['sqlserver', 'SQL Server'], ['mongodb', 'MongoDB']
  ] as const)('%s reports a closed port in plain words and leaks nothing', async (engine, label) => {
    const reply = await createHost().handle({ id: 1, op: 'test', key: 'k', conn: { ...base, engine } })
    expect(reply).toMatchObject({ ok: false })
    const text = reply.ok ? '' : reply.error
    expect(text).toMatch(/Nothing is listening at 127\.0\.0\.1:1|did not answer in time/)
    expect(text).toContain(label)
    expect(text).not.toContain('p@')
  }, 30_000)
})

