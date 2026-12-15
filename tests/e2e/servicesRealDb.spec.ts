import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const SLEEP: Record<string, string> = { postgres: 'SELECT pg_sleep(60)', mysql: 'SELECT SLEEP(60)', sqlserver: "WAITFOR DELAY '00:01:00'" }
const SERVERS = [
  { engine: 'postgres', port: 55432, user: 'postgres', password: 'Dawsha_test1', database: 'postgres' },
  { engine: 'mysql', port: 53306, user: 'root', password: 'Dawsha_test1', database: 'mysql' },
  { engine: 'sqlserver', port: 51433, user: 'sa', password: 'Dawsha_test1!', database: 'master' }
]

for (const server of SERVERS) {
  test(`cancel stops a long ${server.engine} query and the next one still runs`, async () => {
    test.skip(process.env.DAWSHA_REAL_DB !== '1', 'Needs the throwaway database containers')
    const { app, page } = await launchApp(createSandbox())
    try {
      const result = await page.evaluate(async ({ server, sleep }) => {
        const api = (window as unknown as { gridApi: { db: { save(i: unknown): Promise<{ ok: boolean; info?: { id: string } }>; query(id: string, sql: string, w: boolean): Promise<{ ok: boolean; error?: string; result?: { rowCount: number } }>; cancel(): Promise<void> } } }).gridApi
        const saved = await api.db.save({
          name: `${server.engine} cancel`, engine: server.engine, mode: 'details', host: '127.0.0.1', port: server.port, database: server.database, file: '',
          auth: 'password', user: server.user, password: server.password, connectionString: '', ssl: false, readOnly: true
        })
        if (!saved.ok || !saved.info) return { saved: false } as const
        const id = saved.info.id
        const first = await api.db.query(id, 'SELECT 1 AS n', false)
        const slow = api.db.query(id, sleep, false)
        await new Promise((resolve) => setTimeout(resolve, 1500))
        const started = Date.now()
        await api.db.cancel()
        const stopped = await slow
        const elapsed = Date.now() - started
        const after = await api.db.query(id, 'SELECT 2 AS n', false)
        return { saved: true, first: first.ok, stopped: stopped.ok, error: stopped.error ?? '', elapsed, after: after.ok && after.result?.rowCount === 1 } as const
      }, { server, sleep: SLEEP[server.engine] })
      expect(result).toMatchObject({ saved: true, first: true, stopped: false, after: true })
      if (result.saved) {
        expect(result.error).toMatch(/cancel/i)
        expect(result.elapsed).toBeLessThan(5000)
      }
    } finally { await closeApp(app) }
  })
}
