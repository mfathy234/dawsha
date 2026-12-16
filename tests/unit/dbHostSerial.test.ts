import { describe, expect, it } from 'vitest'
import { createHost } from '../../src/main/db/host'
import type { ResolvedConnection } from '../../src/shared/dbConnections'
import type { DbClient } from '../../src/main/db/types'

const conn = { engine: 'postgres', host: 'h', port: 1, database: 'd', file: '', auth: 'password', user: '', password: '', ssl: false, readOnly: false, connectionString: '' } as ResolvedConnection
const tick = () => new Promise((resolve) => setTimeout(resolve, 5))

function fakeClient(log: string[]): DbClient {
  const info = { schema: 's', table: 't', key: ['id'], columns: [{ name: 'id', type: 'int', kind: 'int', nullable: false, readOnly: false, auto: false, hasDefault: false }] }
  return {
    schemas: async () => [], tables: async () => ({ tables: [], more: false }), columns: async () => [], preview: async () => ({}) as never,
    query: async (sql: string) => { log.push(`query ${sql} start`); await tick(); log.push(`query ${sql} end`); return {} as never },
    edit: {
      engine: 'postgres', info: async () => info as never,
      transaction: async (work: (exec: () => Promise<number>) => Promise<unknown>) => {
        log.push('BEGIN'); await tick()
        try { return await work(async () => { await tick(); return 1 }) } finally { log.push('COMMIT') }
      }
    },
    close: async () => undefined
  } as unknown as DbClient
}

const save = (id: number) => ({ id, op: 'apply' as const, key: 'k', conn, schema: 's', table: 't', changes: [{ kind: 'delete', key: { id } }] })

describe('database host', () => {
  it('runs two saves and a query on one connection one after another', async () => {
    const log: string[] = []
    const host = createHost(async () => fakeClient(log))
    const replies = await Promise.all([
      host.handle(save(1)), host.handle(save(2)),
      host.handle({ id: 3, op: 'query', key: 'k', conn, sql: 'select 1' })
    ])
    expect(replies.every((r) => r.ok)).toBe(true)
    expect(log).toEqual(['BEGIN', 'COMMIT', 'BEGIN', 'COMMIT', 'query select 1 start', 'query select 1 end'])
    await host.closeAll()
  })

  it('keeps going after a failed request', async () => {
    const log: string[] = []
    let fail = true
    const client = fakeClient(log)
    client.query = async () => { if (fail) { fail = false; throw new Error('boom') } return {} as never }
    const host = createHost(async () => client)
    const [a, b] = await Promise.all([host.handle({ id: 1, op: 'query', key: 'k', conn, sql: 'x' }), host.handle(save(2))])
    expect(a.ok).toBe(false)
    expect(b.ok).toBe(true)
    await host.closeAll()
  })
})
