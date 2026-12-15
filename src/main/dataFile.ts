import { mkdirSync, renameSync, writeFileSync } from 'node:fs'
import { readFile, rename, writeFile, mkdir, rm } from 'node:fs/promises'
import { dirname } from 'node:path'

export const DATA_FILE_DELAY_MS = 2000

interface DataFileOptions<T> {
  encode: (value: T) => Buffer | string
  decode: (raw: Buffer) => T | null
  delayMs?: number
}

/** One file of app data: loaded async once, written async and atomically after a quiet moment, flushed on quit. */
export class DataFile<T> {
  private pending: { value: T } | null = null
  private timer: ReturnType<typeof setTimeout> | undefined
  private writing: Promise<void> = Promise.resolve()

  constructor(private readonly path: string, private readonly options: DataFileOptions<T>) {}

  async load(): Promise<T | null> {
    try {
      return this.options.decode(await readFile(this.path))
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== 'ENOENT') console.warn(`Could not read ${this.path}`, error)
      return null
    }
  }

  save(value: T): void {
    this.pending = { value }
    clearTimeout(this.timer)
    this.timer = setTimeout(() => { void this.flush() }, this.options.delayMs ?? DATA_FILE_DELAY_MS)
    this.timer.unref?.()
  }

  async flush(): Promise<void> {
    clearTimeout(this.timer)
    const job = this.pending
    this.pending = null
    if (!job) return this.writing
    const temp = `${this.path}.tmp`
    this.writing = this.writing.then(async () => {
      try {
        await mkdir(dirname(this.path), { recursive: true })
        await writeFile(temp, this.options.encode(job.value))
        await rename(temp, this.path)
      } catch (error) {
        await rm(temp, { force: true }).catch(() => undefined)
        console.warn(`Could not save ${this.path}`, error)
      }
    })
    return this.writing
  }

  /** Quit only: the process may end before an async write would finish. */
  flushSync(): void {
    clearTimeout(this.timer)
    const job = this.pending
    this.pending = null
    if (!job) return
    const temp = `${this.path}.tmp`
    try {
      mkdirSync(dirname(this.path), { recursive: true })
      writeFileSync(temp, this.options.encode(job.value))
      renameSync(temp, this.path)
    } catch (error) {
      console.warn(`Could not save ${this.path}`, error)
    }
  }
}
