import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'

const DELAY_MS = 2000
const MAX_ENTRIES = 200

/** The last configuration chosen per checkout, in its own small file: async, atomic and debounced. */
export class SelectedStore {
  private map: Record<string, string> | undefined
  private timer: ReturnType<typeof setTimeout> | undefined
  private writing: Promise<void> = Promise.resolve()
  private dirty = false
  constructor(private readonly file: string, private readonly delayMs = DELAY_MS) {}

  private async load(): Promise<Record<string, string>> {
    if (this.map) return this.map
    let loaded: Record<string, string> = {}
    try {
      const parsed = JSON.parse(await readFile(this.file, 'utf8')) as Record<string, unknown>
      loaded = Object.fromEntries(Object.entries(parsed).filter((entry): entry is [string, string] => typeof entry[1] === 'string').slice(0, MAX_ENTRIES))
    } catch { /* first run */ }
    this.map ??= loaded
    return this.map
  }

  async get(folder: string): Promise<string | null> {
    return (await this.load())[folder] ?? null
  }

  async set(folder: string, id: string): Promise<void> {
    const map = await this.load()
    if (map[folder] === id) return
    map[folder] = id
    const keys = Object.keys(map)
    if (keys.length > MAX_ENTRIES) delete map[keys[0]]
    this.dirty = true
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.flush(), this.delayMs)
    this.timer.unref?.()
  }

  async flush(): Promise<void> {
    clearTimeout(this.timer)
    this.timer = undefined
    if (!this.dirty || !this.map) return this.writing
    this.dirty = false
    const body = JSON.stringify(this.map)
    this.writing = this.writing.then(async () => {
      const temp = `${this.file}.tmp`
      await mkdir(dirname(this.file), { recursive: true })
      await writeFile(temp, body)
      await rename(temp, this.file)
    }).catch(() => undefined)
    return this.writing
  }
}
