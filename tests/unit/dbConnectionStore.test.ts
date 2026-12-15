import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { ConnectionStore, type Cipher } from '../../src/main/db/connectionStore'
import type { DbConnectionInput } from '../../src/shared/dbConnections'

/** Stands in for Electron's safeStorage: reversible, but the plain text never appears in the output. */
const cipher: Cipher & { broken: boolean } = {
  broken: false,
  encryptString(value) {
    if (this.broken) throw new Error('no keychain')
    return Buffer.from('enc:' + Buffer.from(value).reverse().toString('hex'))
  },
  decryptString(value) {
    const text = value.toString()
    if (!text.startsWith('enc:')) throw new Error('bad data')
    return Buffer.from(text.slice(4), 'hex').reverse().toString()
  }
}

const input = (patch: Partial<DbConnectionInput> = {}): DbConnectionInput => ({
  name: 'Store', engine: 'postgres', mode: 'details', host: 'localhost', port: 5432, database: 'store', file: '',
  auth: 'password', user: 'dev', password: 'hunter2-pass', connectionString: '', ssl: false, readOnly: true, ...patch
})

let dir: string
let file: string
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'dawsha-dbstore-'))
  file = join(dir, 'db-connections.json')
  cipher.broken = false
})
afterEach(() => rmSync(dir, { recursive: true, force: true }))

describe('ConnectionStore', () => {
  it('round-trips the password through the cipher and keeps it out of the file and the list', async () => {
    const store = new ConnectionStore(file, cipher)
    const saved = await store.save(input())
    if (!saved.ok) throw new Error(saved.error)
    const onDisk = readFileSync(file, 'utf8')
    expect(onDisk).not.toContain('hunter2-pass')
    expect(onDisk).toContain('secret')
    expect(JSON.stringify(await store.list())).not.toContain('hunter2')
    const opened = await store.get(saved.info.id)
    expect(opened?.resolved).toMatchObject({ host: 'localhost', port: 5432, user: 'dev', password: 'hunter2-pass', readOnly: true })
  })

  it('encrypts a pasted connection string and fills the visible fields from it', async () => {
    const store = new ConnectionStore(file, cipher)
    const string = 'mongodb://admin:s3cr3t-pw@db.local:27019/events?replicaSet=rs0'
    const saved = await store.save(input({ engine: 'mongodb', mode: 'string', connectionString: string, host: '', port: 0, database: '', user: '', password: '' }))
    if (!saved.ok) throw new Error(saved.error)
    expect(saved.info).toMatchObject({ host: 'db.local', port: 27019, database: 'events', mode: 'string' })
    const onDisk = readFileSync(file, 'utf8')
    expect(onDisk).not.toContain('s3cr3t-pw')
    expect(onDisk).not.toContain('replicaSet')
    expect((await store.get(saved.info.id))?.resolved.connectionString).toBe(string)
    expect((await store.get(saved.info.id))?.resolved.password).toBe('s3cr3t-pw')
  })

  it('stores no secret when there is no password', async () => {
    const store = new ConnectionStore(file, cipher)
    cipher.broken = true
    const saved = await store.save(input({ password: '', name: 'Open' }))
    expect(saved.ok).toBe(true)
    expect(readFileSync(file, 'utf8')).not.toContain('"secret"')
  })

  it('refuses to save a password when the OS keychain is unavailable', async () => {
    const store = new ConnectionStore(file, cipher)
    cipher.broken = true
    const saved = await store.save(input())
    expect(saved).toMatchObject({ ok: false })
    expect(await store.list()).toEqual([])
  })

  it('rejects a duplicate name, ignoring case, but allows renaming itself', async () => {
    const store = new ConnectionStore(file, cipher)
    const first = await store.save(input())
    expect(await store.save(input({ name: 'store' }))).toMatchObject({ ok: false, error: 'Use a unique connection name.' })
    if (!first.ok) throw new Error('unreachable')
    expect(await store.save(input({ id: first.info.id, name: 'STORE', password: '' }))).toMatchObject({ ok: true })
  })

  it('keeps the saved password when an edit leaves it blank', async () => {
    const store = new ConnectionStore(file, cipher)
    const first = await store.save(input())
    if (!first.ok) throw new Error('unreachable')
    await store.save(input({ id: first.info.id, database: 'other', password: '' }))
    const opened = await store.get(first.info.id)
    expect(opened?.resolved).toMatchObject({ database: 'other', password: 'hunter2-pass' })
    expect(await store.list()).toHaveLength(1)
  })

  it('never reuses the saved password for another host, port, user or engine', async () => {
    const store = new ConnectionStore(file, cipher)
    const first = await store.save(input())
    if (!first.ok) throw new Error('unreachable')
    for (const patch of [{ host: 'evil.example' }, { port: 5433 }, { user: 'admin' }, { engine: 'mysql' as const }]) {
      await expect(store.withSavedPassword(input({ id: first.info.id, password: '', ...patch }))).rejects.toThrow('Enter the password again')
      expect(await store.save(input({ id: first.info.id, password: '', ...patch }))).toMatchObject({ ok: false, error: expect.stringContaining('Enter the password again') })
    }
    expect((await store.get(first.info.id))?.resolved).toMatchObject({ host: 'localhost', password: 'hunter2-pass' })
    expect(await store.withSavedPassword(input({ id: first.info.id, password: '', host: 'LOCALHOST' }))).toMatchObject({ password: 'hunter2-pass' })
    expect(await store.withSavedPassword(input({ id: first.info.id, host: 'evil.example', password: 'fresh' }))).toMatchObject({ password: 'fresh' })
  })

  it('removes a connection and survives a damaged file', async () => {
    const store = new ConnectionStore(file, cipher)
    const first = await store.save(input())
    if (!first.ok) throw new Error('unreachable')
    expect(await store.remove(first.info.id)).toBe(true)
    expect(await store.remove(first.info.id)).toBe(false)
    writeFileSync(file, '{not json', 'utf8')
    expect(await store.list()).toEqual([])
  })

  it('explains a secret that can no longer be unlocked', async () => {
    const store = new ConnectionStore(file, cipher)
    const first = await store.save(input())
    if (!first.ok) throw new Error('unreachable')
    const data = JSON.parse(readFileSync(file, 'utf8'))
    data.connections[0].secret = Buffer.from('garbage').toString('base64')
    writeFileSync(file, JSON.stringify(data), 'utf8')
    await expect(store.get(first.info.id)).rejects.toThrow(/could not be unlocked/)
  })

  it('serialises quick saves so none is lost', async () => {
    const store = new ConnectionStore(file, cipher)
    await Promise.all(['A', 'B', 'C', 'D'].map((name) => store.save(input({ name, password: '' }))))
    expect((await store.list()).map((c) => c.name).sort()).toEqual(['A', 'B', 'C', 'D'])
  })
})
