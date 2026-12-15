import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'

const WRITE_DELAY_MS = 2000

/** One data file kept in memory: read once, written atomically and asynchronously after a pause, flushed on quit. */
export class DataFile<T> {
  private value: T | null = null
  private timer: ReturnType<typeof setTimeout> | null = null
  private writing: Promise<void> = Promise.resolve()

  constructor(
    private readonly path: string,
    private readonly empty: () => T,
    private readonly delayMs = WRITE_DELAY_MS
  ) {}

  async read(): Promise<T> {
    if (this.value !== null) return this.value
    try {
      this.value = JSON.parse(await readFile(this.path, 'utf8')) as T
    } catch {
      this.value = this.empty()
    }
    return this.value
  }

  async set(value: T): Promise<void> {
    this.value = value
    if (this.timer) clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.flush(), this.delayMs)
  }

  async flush(): Promise<void> {
    if (this.timer) clearTimeout(this.timer)
    this.timer = null
    if (this.value === null) return this.writing
    const text = JSON.stringify(this.value)
    this.writing = this.writing.then(async () => {
      await mkdir(dirname(this.path), { recursive: true })
      const temporary = `${this.path}.tmp`
      await writeFile(temporary, text, { mode: 0o600 })
      await rename(temporary, this.path)
    }).catch(() => undefined)
    return this.writing
  }
}
