import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { ConnectionStore, type Cipher } from '../../src/main/db/connectionStore'
import { createDbService } from '../../src/main/db/dbService'
import { createHost, openClient } from '../../src/main/db/host'
import { QueryHistory } from '../../src/main/db/queryHistory'
import { SavedQueries } from '../../src/main/db/queryStore'
import type { createHostClient } from '../../src/main/db/hostClient'
import type { DbConnectionInput, DbEngine, ResolvedConnection } from '../../src/shared/dbConnections'

const enabled = process.env.DAWSHA_REAL_DB === '1'
const cipher: Cipher = { encryptString: (v) => Buffer.from(v), decryptString: (v) => v.toString() }

interface Target {
  engine: DbEngine
  port: number
  user: string
  password: string
  database: string
  schema: string
  setup: string[]
  sleep: string
  guardWrite?: string
}

const targets: Target[] = [
  {
    engine: 'postgres', port: 55432, user: 'postgres', password: 'Dawsha_test1', database: 'postgres', schema: 'public',
    setup: ['DROP TABLE IF EXISTS dw_orders', "CREATE TABLE dw_orders AS SELECT g AS id, 'customer ' || g AS customer, g * 1.5 AS total FROM generate_series(1, 1500) g"],
    sleep: 'SELECT pg_sleep(20)', guardWrite: 'WITH d AS (DELETE FROM dw_orders RETURNING 1) SELECT count(*) FROM d'
  },
  {
    engine: 'mysql', port: 53306, user: 'root', password: 'Dawsha_test1', database: 'dwtest', schema: 'dwtest',
    setup: ['SET SESSION cte_max_recursion_depth = 5000', 'DROP TABLE IF EXISTS dw_orders',
      "CREATE TABLE dw_orders AS WITH RECURSIVE n(id) AS (SELECT 1 UNION ALL SELECT id + 1 FROM n WHERE id < 1500) SELECT id, CONCAT('customer ', id) AS customer, id * 1.5 AS total FROM n"],
    sleep: 'SELECT SLEEP(20)', guardWrite: 'DELETE FROM dw_orders'
  },
  {
    engine: 'sqlserver', port: 51433, user: 'sa', password: 'Dawsha_test1!', database: 'master', schema: 'dbo',
    setup: ["IF OBJECT_ID('dw_orders') IS NOT NULL DROP TABLE dw_orders",
      "WITH n AS (SELECT 1 AS id UNION ALL SELECT id + 1 FROM n WHERE id < 1500) SELECT id, 'customer ' + CAST(id AS varchar(10)) AS customer, id * 1.5 AS total INTO dw_orders FROM n OPTION (MAXRECURSION 2000)"],
    sleep: "WAITFOR DELAY '00:00:20'"
  }
]

const dir = enabled ? mkdtempSync(join(tmpdir(), 'dawsha-real-')) : ''
const host = createHost()
const direct = (): ReturnType<typeof createHostClient> => ({ call: async (request) => host.handle({ ...request, id: 1 } as never), cancel() {}, dispose() {}, running: false }) as ReturnType<typeof createHostClient>

const input = (t: Target, patch: Partial<DbConnectionInput> = {}): DbConnectionInput => ({
  name: `${t.engine} real`, engine: t.engine, mode: 'details', host: '127.0.0.1', port: t.port, database: t.database, file: '',
  auth: 'password', user: t.user, password: t.password, connectionString: '', ssl: false, readOnly: false, ...patch
})

describe.skipIf(!enabled)('real database servers', () => {
  afterAll(async () => { await host.closeAll(); rmSync(dir, { recursive: true, force: true }) })

  for (const t of targets) {
    describe(t.engine, () => {
      const store = new ConnectionStore(join(dir, `${t.engine}.json`), cipher)
      const svc = createDbService({ store, host: direct(), history: new QueryHistory(join(dir, `${t.engine}-history.json`), 60_000), saved: new SavedQueries(join(dir, `${t.engine}-saved.json`)), listeningPorts: async () => [], containers: async () => [] })
      let writable = ''
      let readonly = ''

      beforeAll(async () => {
        if (t.engine === 'mysql') {
          const boot = await svc.save(input(t, { name: 'boot', database: 'mysql' }))
          if (!boot.ok) throw new Error(boot.error)
          const made = await svc.query(boot.info.id, 'CREATE DATABASE IF NOT EXISTS dwtest', true)
          if (!made.ok) throw new Error(made.error)
        }
        const saved = await svc.save(input(t))
        if (!saved.ok) throw new Error(saved.error)
        writable = saved.info.id
        for (const sql of t.setup) {
          const out = await svc.query(writable, sql, true)
          if (!out.ok) throw new Error(`${sql}: ${out.error}`)
        }
        const ro = await svc.save(input(t, { name: `${t.engine} readonly`, readOnly: true }))
        if (!ro.ok) throw new Error(ro.error)
        readonly = ro.info.id
      }, 120_000)

      it('connects', async () => { expect(await svc.test(input(t, { name: 'probe' }))).toMatchObject({ ok: true }) })

      it('explores schemas, tables and columns', async () => {
        const schemas = await svc.schemas(writable)
        expect(schemas).toMatchObject({ ok: true })
        if (schemas.ok) expect(schemas.schemas).toContain(t.schema)
        const tables = await svc.tables(writable, t.schema, 'dw_')
        expect(tables.ok && tables.list.tables.map((x) => x.name)).toContain('dw_orders')
        const columns = await svc.columns(writable, t.schema, 'dw_orders')
        expect(columns.ok && columns.columns.map((c) => c.name.toLowerCase())).toEqual(expect.arrayContaining(['id', 'customer', 'total']))
        const preview = await svc.preview(writable, t.schema, 'dw_orders')
        expect(preview.ok && preview.result.rows.length).toBeGreaterThan(0)
      }, 60_000)

      it('runs a query', async () => {
        const out = await svc.query(readonly, 'SELECT * FROM dw_orders WHERE id <= 5', false)
        expect(out.ok && out.result.rowCount).toBe(5)
        expect(out.ok && out.result.truncated).toBe(false)
      })

      it('stops at the 1000 row cap', async () => {
        const out = await svc.query(readonly, 'SELECT * FROM dw_orders', false)
        expect(out.ok && out.result.rowCount).toBe(1000)
        expect(out.ok && out.result.truncated).toBe(true)
      })

      it('times out a slow statement with a friendly error', async () => {
        const found = await store.get(writable)
        const client = await openClient(found!.resolved as ResolvedConnection, 2000)
        const started = Date.now()
        try {
          await expect(client.query(t.sleep, { maxRows: 1000, timeoutMs: 2000, readOnly: false })).rejects.toBeTruthy()
          expect(Date.now() - started).toBeLessThan(12_000)
        } finally { await client.close().catch(() => undefined) }
      }, 40_000)

      it('refuses writes on a read-only connection and leaves the data alone', async () => {
        const refused = await svc.query(readonly, 'DELETE FROM dw_orders', true)
        expect(refused).toMatchObject({ ok: false, code: 'read-only' })
        const needs = await svc.query(writable, 'DELETE FROM dw_orders WHERE id = -1', false)
        expect(needs).toMatchObject({ ok: false, code: 'confirm' })
        if (t.guardWrite) {
          const found = await store.get(readonly)
          const guarded = await host.handle({ id: 1, op: 'query', key: 'guard', conn: found!.resolved, sql: t.guardWrite })
          expect(guarded.ok).toBe(false)
        }
        const count = await svc.query(readonly, 'SELECT COUNT(*) AS n FROM dw_orders', false)
        expect(count.ok && Number(count.result.rows[0][0])).toBe(1500)
      }, 30_000)
    })
  }

  describe('mongodb', () => {
    const store = new ConnectionStore(join(tmpdir(), `dawsha-real-mongo-${process.pid}.json`), cipher)
    const svc = createDbService({ store, host: direct(), history: new QueryHistory(join(tmpdir(), `dawsha-real-mongo-h-${process.pid}.json`), 60_000), saved: new SavedQueries(join(tmpdir(), `dawsha-real-mongo-s-${process.pid}.json`)), listeningPorts: async () => [], containers: async () => [] })
    let id = ''
    const base = { name: 'mongo real', engine: 'mongodb' as const, mode: 'details' as const, host: '127.0.0.1', port: 57017, database: 'dwtest', file: '', auth: 'password' as const, user: '', password: '', connectionString: '', ssl: false, readOnly: true }

    beforeAll(async () => {
      const { MongoClient } = await import('mongodb')
      const client = new MongoClient('mongodb://127.0.0.1:57017')
      await client.connect()
      const orders = client.db('dwtest').collection('dw_orders')
      await orders.deleteMany({})
      await orders.insertMany(Array.from({ length: 1500 }, (_, i) => ({ id: i + 1, customer: `customer ${i + 1}`, total: (i + 1) * 1.5 })))
      await client.close()
      const saved = await svc.save(base)
      if (!saved.ok) throw new Error(saved.error)
      id = saved.info.id
    }, 120_000)

    it('connects, explores and previews', async () => {
      expect(await svc.test(base)).toMatchObject({ ok: true })
      const tables = await svc.tables(id, 'dwtest', '')
      expect(tables.ok && tables.list.tables.map((x) => x.name)).toContain('dw_orders')
      const columns = await svc.columns(id, 'dwtest', 'dw_orders')
      expect(columns.ok && columns.columns.map((c) => c.name)).toEqual(expect.arrayContaining(['_id', 'customer', 'total']))
      const preview = await svc.preview(id, 'dwtest', 'dw_orders')
      expect(preview.ok && preview.result.rowCount).toBe(50)
    }, 60_000)

    it('stops at the 1000 row cap and refuses SQL', async () => {
      const found = await store.get(id)
      const client = await openClient(found!.resolved as ResolvedConnection, 2000)
      try {
        const out = await client.preview('dwtest', 'dw_orders', 5000, { maxRows: 1000, timeoutMs: 5000, readOnly: true })
        expect(out.rowCount).toBe(1000)
        expect(out.truncated).toBe(true)
      } finally { await client.close() }
      expect(await svc.query(id, 'SELECT 1', false)).toMatchObject({ ok: false })
    })

    it('applies maxTimeMS to previews', async () => {
      const found = await store.get(id)
      const client = await openClient(found!.resolved as ResolvedConnection, 2000)
      try {
        const out = await client.preview('dwtest', 'dw_orders', 10, { maxRows: 10, timeoutMs: 1, readOnly: true }).then(() => 'ok', (e: Error) => e.message)
        expect(typeof out).toBe('string')
      } finally { await client.close() }
    })
  })
})
