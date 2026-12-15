import { createHash, randomBytes } from 'node:crypto'
import { mkdir, readdir, readFile, rename, rm, stat, writeFile } from 'node:fs/promises'
import { mkdirSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { normalizeFolder } from '../../shared/folderKey'
import { FILE_CAPS, PROJECT_MAX_BYTES, pruneEntries, type HistoryCaps, type HistoryEntry, type HistorySource } from '../../shared/localHistoryCaps'

export const FLUSH_DELAY_MS = 2500
const MAX_CACHED = 24
const MAX_SNAPSHOT_BYTES = 1024 * 1024

const digest = (value: string): string => createHash('sha1').update(value).digest('hex').slice(0, 20)

interface Loaded {
  dir: string
  file: string
  entries: HistoryEntry[]
  dirty: boolean
}

export interface RecordOptions {
  source: HistorySource
  by?: string
  label?: string
  at?: number
}

/**
 * Saved versions of project files, kept under the app's data folder (never in the project).
 * One JSON file per project file, written async, atomically and debounced; a quit flushes what is pending.
 */
export class HistoryStore {
  private readonly cache = new Map<string, Loaded>()
  private timer: NodeJS.Timeout | null = null
  private writing: Promise<void> = Promise.resolve()

  constructor(private readonly root: string, private readonly caps: HistoryCaps = FILE_CAPS, private readonly now: () => number = Date.now, private readonly delay = FLUSH_DELAY_MS) {}

  private locate(folder: string, rel: string): { key: string; dir: string; file: string } {
    const dir = join(this.root, digest(normalizeFolder(folder)))
    const name = digest(rel.replace(/\\/g, '/'))
    return { key: `${dir}/${name}`, dir, file: join(dir, `${name}.json`) }
  }

  private async load(folder: string, rel: string): Promise<Loaded> {
    const where = this.locate(folder, rel)
    const cached = this.cache.get(where.key)
    if (cached) {
      this.cache.delete(where.key)
      this.cache.set(where.key, cached)
      return cached
    }
    let entries: HistoryEntry[] = []
    try {
      const parsed = JSON.parse(await readFile(where.file, 'utf8')) as { entries?: HistoryEntry[] }
      if (Array.isArray(parsed.entries)) entries = parsed.entries.filter((entry) => typeof entry?.text === 'string' && typeof entry.at === 'number')
    } catch { /* No history yet, or an unreadable file that is replaced on the next write. */ }
    const loaded: Loaded = { dir: where.dir, file: where.file, entries, dirty: false }
    const racing = this.cache.get(where.key)
    if (racing) return racing
    this.cache.set(where.key, loaded)
    this.evict()
    return loaded
  }

  private evict(): void {
    for (const [key, loaded] of this.cache) {
      if (this.cache.size <= MAX_CACHED) return
      if (!loaded.dirty) this.cache.delete(key)
    }
  }

  async record(folder: string, rel: string, text: string, options: RecordOptions): Promise<boolean> {
    if (Buffer.byteLength(text, 'utf8') > MAX_SNAPSHOT_BYTES) return false
    const loaded = await this.load(folder, rel)
    const last = loaded.entries[loaded.entries.length - 1]
    if (last && last.text === text) return false
    const at = options.at ?? this.now()
    loaded.entries = pruneEntries([...loaded.entries, { id: `${at.toString(36)}-${randomBytes(3).toString('hex')}`, at, source: options.source, ...(options.by ? { by: options.by } : {}), ...(options.label ? { label: options.label } : {}), text }], this.now(), this.caps)
    loaded.dirty = true
    this.schedule()
    return true
  }

  async list(folder: string, rel: string): Promise<Array<Omit<HistoryEntry, 'text'> & { size: number }>> {
    const loaded = await this.load(folder, rel)
    return loaded.entries.map(({ text, ...rest }) => ({ ...rest, size: Buffer.byteLength(text, 'utf8') })).reverse()
  }

  async read(folder: string, rel: string, id: string): Promise<string | null> {
    const loaded = await this.load(folder, rel)
    return loaded.entries.find((entry) => entry.id === id)?.text ?? null
  }

  private schedule(): void {
    if (this.timer) return
    this.timer = setTimeout(() => {
      this.timer = null
      void this.flush()
    }, this.delay)
    this.timer.unref()
  }

  /** Writes every changed file now, one atomic rename each. Calls queue behind each other. */
  flush(): Promise<void> {
    if (this.timer) { clearTimeout(this.timer); this.timer = null }
    const next = this.writing.then(() => this.writeDirty()).catch(() => undefined)
    this.writing = next
    return next
  }

  private async writeDirty(): Promise<void> {
    const dirs = new Set<string>()
    for (const loaded of [...this.cache.values()]) {
      if (!loaded.dirty) continue
      loaded.dirty = false
      try {
        await mkdir(loaded.dir, { recursive: true })
        const temp = `${loaded.file}.${process.pid}.tmp`
        await writeFile(temp, JSON.stringify({ entries: loaded.entries }), 'utf8')
        await rename(temp, loaded.file)
        dirs.add(loaded.dir)
      } catch {
        loaded.dirty = true
      }
    }
    for (const dir of dirs) await this.trimProject(dir)
  }

  /** Over the project's byte cap, the files touched longest ago go first. */
  private async trimProject(dir: string): Promise<void> {
    try {
      const names = (await readdir(dir)).filter((name) => name.endsWith('.json'))
      const infos = await Promise.all(names.map(async (name) => ({ name, info: await stat(join(dir, name)) })))
      let total = infos.reduce((sum, item) => sum + item.info.size, 0)
      for (const item of infos.sort((a, b) => a.info.mtimeMs - b.info.mtimeMs)) {
        if (total <= PROJECT_MAX_BYTES) return
        total -= item.info.size
        await rm(join(dir, item.name), { force: true })
        for (const [key, loaded] of this.cache) if (loaded.file === join(dir, item.name)) this.cache.delete(key)
      }
    } catch { /* A folder that vanished has nothing to trim. */ }
  }

  /** For quitting: the one place a synchronous write is allowed, because the process is about to end. */
  flushSync(): void {
    if (this.timer) { clearTimeout(this.timer); this.timer = null }
    for (const loaded of this.cache.values()) {
      if (!loaded.dirty) continue
      try {
        mkdirSync(loaded.dir, { recursive: true })
        const temp = `${loaded.file}.${process.pid}.tmp`
        writeFileSync(temp, JSON.stringify({ entries: loaded.entries }), 'utf8')
        renameSync(temp, loaded.file)
        loaded.dirty = false
      } catch { /* Nothing more can be done while quitting. */ }
    }
  }

  pending(): boolean {
    return this.timer !== null || [...this.cache.values()].some((loaded) => loaded.dirty)
  }
}
