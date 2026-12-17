import { randomUUID } from 'node:crypto'
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import type { DbOutcome } from '../../shared/dbConnections'

export const SAVED_PER_CONNECTION = 100
export const SAVED_TOTAL = 1000
export const SAVED_NAME_CHARS = 80
export const SAVED_SQL_CHARS = 50_000

export interface SavedQuery { id: string; name: string; sql: string; at: number }
interface Stored extends SavedQuery { connectionId: string }
export interface SavedCipher { encryptString(value: string): Buffer; decryptString(value: Buffer): string }

const ID = /^[A-Za-z0-9-]{1,64}$/

/** Named queries per connection, in `db-saved-queries.json`. Encrypted when a cipher is given; every change is written atomically before it returns. */
export class SavedQueries {
  private entries: Stored[] | undefined
  private writing: Promise<unknown> = Promise.resolve()
  private turn: Promise<unknown> = Promise.resolve()
  constructor(private readonly file: string, private readonly cipher?: SavedCipher, private readonly now: () => number = Date.now) {}

  private async load(): Promise<Stored[]> {
    if (this.entries) return this.entries
    try {
      const stored = JSON.parse(await readFile(this.file, 'utf8')) as { entries?: Stored[]; secret?: string }
      const parsed = typeof stored.secret === 'string' && this.cipher
        ? JSON.parse(this.cipher.decryptString(Buffer.from(stored.secret, 'base64'))) as { entries?: Stored[] }
        : stored
      this.entries = Array.isArray(parsed.entries)
        ? parsed.entries.filter((e) => typeof e?.sql === 'string' && typeof e.name === 'string' && typeof e.connectionId === 'string' && ID.test(String(e.id))).slice(0, SAVED_TOTAL)
        : []
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw new Error('The saved queries file could not be read, so it was left untouched.')
      this.entries = []
    }
    return this.entries
  }

  private serial<T>(work: () => Promise<T>): Promise<T> {
    const run = this.turn.then(work, work)
    this.turn = run.catch(() => undefined)
    return run
  }

  private persist(entries: Stored[]): Promise<void> {
    const plain = JSON.stringify({ entries })
    const body = this.cipher
      ? JSON.stringify({ version: 2, secret: this.cipher.encryptString(plain).toString('base64') })
      : JSON.stringify({ version: 1, entries })
    const run = this.writing.then(async () => {
      await mkdir(dirname(this.file), { recursive: true })
      const temp = `${this.file}.${process.pid}.tmp`
      await writeFile(temp, body, { encoding: 'utf8', mode: 0o600 })
      await rename(temp, this.file)
    })
    this.writing = run.catch(() => undefined)
    return run
  }

  async list(connectionId: string): Promise<SavedQuery[]> {
    return (await this.load()).filter((e) => e.connectionId === connectionId)
      .map(({ id, name, sql, at }) => ({ id, name, sql, at })).sort((a, b) => a.name.localeCompare(b.name))
  }

  /** Adds a query, or replaces the one named by `idToUpdate`. A name already used by another query is refused. */
  save(connectionId: string, name: unknown, sql: unknown, idToUpdate?: unknown): Promise<DbOutcome<{ query: SavedQuery }>> {
    return this.serial(() => this.saveNow(connectionId, name, sql, idToUpdate))
  }

  private async saveNow(connectionId: string, name: unknown, sql: unknown, idToUpdate?: unknown): Promise<DbOutcome<{ query: SavedQuery }>> {
    const label = typeof name === 'string' ? name.trim() : ''
    if (!label || label.length > SAVED_NAME_CHARS || /[\0\r\n]/.test(label)) return { ok: false, error: `Give the query a name of up to ${SAVED_NAME_CHARS} characters.` }
    if (typeof sql !== 'string' || !sql.trim() || sql.includes('\0')) return { ok: false, error: 'Write a statement to save.' }
    if (sql.length > SAVED_SQL_CHARS) return { ok: false, error: 'This statement is too long to save.' }
    if (idToUpdate !== undefined && (typeof idToUpdate !== 'string' || !ID.test(idToUpdate))) return { ok: false, error: 'This saved query no longer exists.' }
    const entries = await this.load()
    const mine = entries.filter((e) => e.connectionId === connectionId)
    const same = mine.find((e) => e.name.toLowerCase() === label.toLowerCase())
    if (same && same.id !== idToUpdate) return { ok: false, error: `A saved query named "${same.name}" already exists on this connection.` }
    const target = idToUpdate === undefined ? undefined : mine.find((e) => e.id === idToUpdate)
    if (idToUpdate !== undefined && !target) return { ok: false, error: 'This saved query no longer exists.' }
    if (!target && (mine.length >= SAVED_PER_CONNECTION || entries.length >= SAVED_TOTAL)) {
      return { ok: false, error: `A connection keeps up to ${SAVED_PER_CONNECTION} saved queries. Delete one to make room.` }
    }
    const next: Stored = { id: target?.id ?? randomUUID(), connectionId, name: label, sql, at: this.now() }
    const updated = target ? entries.map((e) => (e === target ? next : e)) : [...entries, next]
    try { await this.persist(updated) } catch { return { ok: false, error: 'Dawsha could not save the query to disk.' } }
    this.entries = updated
    return { ok: true, query: { id: next.id, name: next.name, sql: next.sql, at: next.at } }
  }

  remove(connectionId: string, queryId: unknown): Promise<boolean> {
    return this.serial(() => this.removeNow(connectionId, queryId))
  }

  private async removeNow(connectionId: string, queryId: unknown): Promise<boolean> {
    if (typeof queryId !== 'string' || !ID.test(queryId)) return false
    const entries = await this.load()
    if (!entries.some((e) => e.connectionId === connectionId && e.id === queryId)) return false
    const updated = entries.filter((e) => !(e.connectionId === connectionId && e.id === queryId))
    await this.persist(updated)
    this.entries = updated
    return true
  }

  /** A removed connection takes its saved queries with it. */
  forget(connectionId: string): Promise<void> {
    return this.serial(() => this.forgetNow(connectionId))
  }

  private async forgetNow(connectionId: string): Promise<void> {
    const entries = await this.load()
    if (!entries.some((e) => e.connectionId === connectionId)) return
    const updated = entries.filter((e) => e.connectionId !== connectionId)
    await this.persist(updated)
    this.entries = updated
  }
}
