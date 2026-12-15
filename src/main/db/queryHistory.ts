import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'

export const HISTORY_LIMIT = 100
export const HISTORY_SQL_CHARS = 10 * 1024
export const HISTORY_DEBOUNCE_MS = 2000

export interface HistoryCipher { encryptString(value: string): Buffer; decryptString(value: Buffer): string }

export interface HistoryEntry { connectionId: string; sql: string; at: number; ms: number; rows: number; error?: string }

/** Recent statements, in their own file, encrypted when a cipher is given (a plain file from an older version is still read and is replaced on the next write). Writes are async, atomic and debounced; `flush` runs on quit. */
export class QueryHistory {
  private entries: HistoryEntry[] | undefined
  private timer: ReturnType<typeof setTimeout> | undefined
  private writing: Promise<void> = Promise.resolve()
  constructor(private readonly file: string, private readonly delayMs = HISTORY_DEBOUNCE_MS, private readonly cipher?: HistoryCipher) {}

  private async load(): Promise<HistoryEntry[]> {
    if (this.entries) return this.entries
    try {
      const stored = JSON.parse(await readFile(this.file, 'utf8')) as { entries?: HistoryEntry[]; secret?: string }
      const parsed = typeof stored.secret === 'string' && this.cipher
        ? JSON.parse(this.cipher.decryptString(Buffer.from(stored.secret, 'base64'))) as { entries?: HistoryEntry[] }
        : stored
      this.entries = Array.isArray(parsed.entries) ? parsed.entries.filter((e) => typeof e?.sql === 'string' && typeof e.connectionId === 'string').slice(0, HISTORY_LIMIT) : []
    } catch { this.entries = [] }
    return this.entries
  }

  async list(connectionId: string): Promise<HistoryEntry[]> {
    return (await this.load()).filter((entry) => entry.connectionId === connectionId)
  }

  async add(entry: HistoryEntry): Promise<void> {
    const entries = await this.load()
    const sql = entry.sql.length > HISTORY_SQL_CHARS ? entry.sql.slice(0, HISTORY_SQL_CHARS) : entry.sql
    const rest = entries.filter((e) => !(e.connectionId === entry.connectionId && e.sql === sql))
    this.entries = [{ ...entry, sql }, ...rest].slice(0, HISTORY_LIMIT)
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.flush(), this.delayMs)
    this.timer.unref?.()
  }

  async forget(connectionId: string): Promise<void> {
    const entries = await this.load()
    this.entries = entries.filter((e) => e.connectionId !== connectionId)
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.flush(), this.delayMs)
    this.timer.unref?.()
  }

  async clear(connectionId?: string): Promise<void> {
    const entries = await this.load()
    this.entries = connectionId ? entries.filter((e) => e.connectionId !== connectionId) : []
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.flush(), this.delayMs)
    this.timer.unref?.()
  }

  private serialize(entries: HistoryEntry[]): string {
    const plain = JSON.stringify({ entries })
    if (!this.cipher) return JSON.stringify({ version: 1, entries })
    return JSON.stringify({ version: 2, secret: this.cipher.encryptString(plain).toString('base64') })
  }

  flush(): Promise<void> {
    clearTimeout(this.timer)
    this.timer = undefined
    const entries = this.entries
    if (!entries) return this.writing
    this.writing = this.writing.then(async () => {
      let body: string
      try { body = this.serialize(entries) } catch { return }
      await mkdir(dirname(this.file), { recursive: true })
      const temp = `${this.file}.${process.pid}.tmp`
      await writeFile(temp, body, { encoding: 'utf8', mode: 0o600 })
      await rename(temp, this.file)
    }).catch(() => undefined)
    return this.writing
  }
}
