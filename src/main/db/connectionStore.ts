import { randomUUID } from 'node:crypto'
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import {
  infoOf, MAX_CONNECTIONS, resolveConnection, type DbConnectionInfo, type DbConnectionInput, type DbOutcome, type ResolvedConnection
} from '../../shared/dbConnections'

export interface Cipher { encryptString(value: string): Buffer; decryptString(value: Buffer): string }

type PublicFields = Omit<DbConnectionInfo, 'address'>
interface StoredConnection extends PublicFields {
  /** Base64 of the encrypted JSON `{ password, connectionString }`; absent when there is nothing secret to keep. */
  secret?: string
}
interface Secret { password: string; connectionString: string }
interface StoreFile { version: 1; connections: StoredConnection[] }

const UNAVAILABLE = 'Secure OS credential storage is unavailable, so a password cannot be saved. Remove the password or enable the system keychain.'

/** Saved database connections. Metadata is plain JSON in the app's data folder; passwords and connection strings are encrypted. */
export class ConnectionStore {
  private queue: Promise<unknown> = Promise.resolve()
  constructor(private readonly file: string, private readonly cipher: Cipher) {}

  private async read(): Promise<StoredConnection[]> {
    try {
      const parsed = JSON.parse(await readFile(this.file, 'utf8')) as Partial<StoreFile>
      return Array.isArray(parsed.connections) ? parsed.connections.filter((c) => c && typeof c.id === 'string' && typeof c.name === 'string') : []
    } catch { return [] }
  }

  private async write(connections: StoredConnection[]): Promise<void> {
    await mkdir(dirname(this.file), { recursive: true })
    const temp = `${this.file}.${process.pid}.tmp`
    await writeFile(temp, JSON.stringify({ version: 1, connections } satisfies StoreFile, null, 2), { encoding: 'utf8', mode: 0o600 })
    await rename(temp, this.file)
  }

  /** Runs changes one at a time so two quick saves cannot overwrite each other. */
  private serial<T>(task: () => Promise<T>): Promise<T> {
    const next = this.queue.then(task, task)
    this.queue = next.catch(() => undefined)
    return next
  }

  private seal(secret: Secret): string | undefined {
    if (!secret.password && !secret.connectionString) return undefined
    return this.cipher.encryptString(JSON.stringify(secret)).toString('base64')
  }

  private open(record: StoredConnection): Secret {
    if (!record.secret) return { password: '', connectionString: '' }
    try {
      const parsed = JSON.parse(this.cipher.decryptString(Buffer.from(record.secret, 'base64'))) as Partial<Secret>
      return { password: typeof parsed.password === 'string' ? parsed.password : '', connectionString: typeof parsed.connectionString === 'string' ? parsed.connectionString : '' }
    } catch { throw new Error('The saved password could not be unlocked. Edit the connection and enter it again.') }
  }

  private publicOf(record: StoredConnection): DbConnectionInfo {
    const { secret: _secret, ...fields } = record
    return { ...fields, address: record.engine === 'sqlite' ? record.file : `${record.host}:${record.port}` }
  }

  async list(): Promise<DbConnectionInfo[]> {
    return (await this.read()).map((record) => this.publicOf(record))
  }

  /** The connection with its secrets opened; for the main process only. */
  async get(id: string): Promise<{ info: DbConnectionInfo; resolved: ResolvedConnection } | null> {
    const record = (await this.read()).find((c) => c.id === id)
    if (!record) return null
    const secret = this.open(record)
    const { secret: _s, id: _id, name: _n, mode: _m, address: _a, ...fields } = { ...record, address: '' }
    return {
      info: this.publicOf(record),
      resolved: { ...fields, password: secret.password, connectionString: secret.connectionString }
    }
  }

  /** Fills a blank password from the saved connection, so editing does not make the user retype it. */
  async withSavedPassword(input: DbConnectionInput): Promise<DbConnectionInput> {
    if (!input.id || input.password || input.mode === 'string') return input
    const record = (await this.read()).find((c) => c.id === input.id)
    if (!record) return input
    const password = this.open(record).password
    if (!password) return input
    const sameTarget = record.engine === input.engine && record.host.trim().toLowerCase() === input.host.trim().toLowerCase() && record.port === input.port && record.user === input.user
    if (!sameTarget) throw new Error('The saved password only works with the saved engine, host, port and user. Enter the password again.')
    return { ...input, password }
  }

  save(raw: DbConnectionInput): Promise<DbOutcome<{ info: DbConnectionInfo }>> {
    return this.serial(async () => {
      let input: DbConnectionInput
      try { input = await this.withSavedPassword(raw) } catch (error) { return { ok: false, error: (error as Error).message } }
      const records = await this.read()
      const name = input.name.trim()
      if (records.some((c) => c.id !== input.id && c.name.toLowerCase() === name.toLowerCase())) return { ok: false, error: 'Use a unique connection name.' }
      if (!input.id && records.length >= MAX_CONNECTIONS) return { ok: false, error: `You can save up to ${MAX_CONNECTIONS} connections.` }
      if (input.id && !records.some((c) => c.id === input.id)) return { ok: false, error: 'This connection no longer exists.' }
      const resolved = resolveConnection({ ...input, name })
      if (!resolved.ok) return resolved
      let secret: string | undefined
      try {
        secret = this.seal({ password: resolved.value.password, connectionString: input.mode === 'string' ? input.connectionString : '' })
      } catch { return { ok: false, error: UNAVAILABLE } }
      const id = input.id ?? randomUUID()
      const info = infoOf(id, { ...input, name }, resolved.value)
      const { address: _address, ...fields } = info
      const next: StoredConnection = secret ? { ...fields, secret } : fields
      await this.write(input.id ? records.map((c) => (c.id === id ? next : c)) : [...records, next])
      return { ok: true, info }
    })
  }

  remove(id: string): Promise<boolean> {
    return this.serial(async () => {
      const records = await this.read()
      if (!records.some((c) => c.id === id)) return false
      await this.write(records.filter((c) => c.id !== id))
      return true
    })
  }
}
