import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { mkdir, rename, rm, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { setAgyPathOverride } from './agyInstall'
import { LayoutSnapshotStore } from './layoutSnapshots'
import type { LayoutSnapshot } from '../shared/layoutSnapshots'
import { companionOnByDefault } from '../shared/companion'
import { defaultSettings, migrateSettings } from '../shared/settingsSchema'
import type { Settings, SettingsLoadResult } from '../shared/types'

const RENAME_TRIES = 3
const RENAME_WAIT_MS = 50
const SAVE_DELAY_MS = 150

function pause(ms: number): void {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms)
}

function renameWithRetry(from: string, to: string): void {
  for (let attempt = 1; ; attempt += 1) {
    try {
      renameSync(from, to)
      return
    } catch (error) {
      if (attempt >= RENAME_TRIES) throw error
      pause(RENAME_WAIT_MS)
    }
  }
}

async function renameWithRetryAsync(from: string, to: string): Promise<void> {
  for (let attempt = 1; ; attempt += 1) {
    try {
      await rename(from, to)
      return
    } catch (error) {
      if (attempt >= RENAME_TRIES) throw error
      await new Promise((resolve) => setTimeout(resolve, RENAME_WAIT_MS))
    }
  }
}

function withoutShippedLineLimit(raw: unknown): unknown {
  if (typeof raw !== 'object' || raw === null) return raw
  const data = raw as Record<string, unknown>
  const wroteByDefault = data.lastSeenVersion === '1.10.0' || data.lastSeenVersion === '1.10.1'
  return wroteByDefault && data.limitLineLength === true ? { ...data, limitLineLength: false } : data
}

// 1.10.0 to 1.10.3 saved the catch-up card as on without anyone choosing it; it now only shows when turned on.
const SHIPPED_CATCH_UP = new Set(['1.10.0', '1.10.1', '1.10.2', '1.10.3'])

function withoutShippedCatchUp(raw: unknown): unknown {
  if (typeof raw !== 'object' || raw === null) return raw
  const data = raw as Record<string, unknown>
  return SHIPPED_CATCH_UP.has(String(data.lastSeenVersion)) && data.catchUp === true ? { ...data, catchUp: false } : data
}

export class SettingsStore {
  private readonly listeners = new Set<(settings: Settings) => void>()
  private settings: Settings = defaultSettings()
  private warning: string | null = null
  private dirty = false
  private writing = false
  private rerun = false
  private timer: NodeJS.Timeout | null = null
  private flushed = 0

  private readonly snapshots: LayoutSnapshotStore

  constructor(private readonly filePath: string) {
    this.snapshots = new LayoutSnapshotStore(join(dirname(filePath), 'layout-snapshots.json'))
  }

  load(): SettingsLoadResult {
    try {
      const text = readFileSync(this.filePath, 'utf8')
      this.settings = migrateSettings(companionOnByDefault(withoutShippedCatchUp(withoutShippedLineLimit(JSON.parse(text)))))
      setAgyPathOverride(this.settings.agyPath)
    } catch (error) {
      this.settings = defaultSettings()
      this.warning = this.handleLoadError(error)
    }
    return { settings: this.settings, warning: this.warning }
  }

  get(): Settings {
    return this.settings
  }

  onChange(listener: (settings: Settings) => void): () => void {
    this.listeners.add(listener)
    return () => { this.listeners.delete(listener) }
  }

  update(patch: Partial<Settings>): Settings {
    this.settings = migrateSettings({ ...this.settings, ...patch })
    setAgyPathOverride(this.settings.agyPath)
    this.save()
    if (patch.workspace) this.captureLayoutSnapshot()
    for (const listener of this.listeners) listener(this.settings)
    return this.settings
  }

  layoutSnapshots(): LayoutSnapshot[] {
    return this.snapshots.list(this.settings)
  }

  captureLayoutSnapshot(): void {
    try { this.snapshots.capture(this.settings) }
    catch (error) { console.warn('Could not save a layout snapshot.', error) }
  }

  save(): void {
    this.dirty = true
    if (this.timer || this.writing) {
      if (this.writing) this.rerun = true
      return
    }
    this.timer = setTimeout(() => { this.timer = null; void this.write() }, SAVE_DELAY_MS)
    this.timer.unref()
  }

  private async write(): Promise<void> {
    if (this.writing) { this.rerun = true; return }
    this.writing = true
    this.rerun = false
    this.dirty = false
    const generation = this.flushed
    const temp = `${this.filePath}.tmp`
    try {
      await mkdir(dirname(this.filePath), { recursive: true })
      await writeFile(temp, JSON.stringify(this.settings), 'utf8')
      if (generation !== this.flushed) { await rm(temp, { force: true }); return }
      await renameWithRetryAsync(temp, this.filePath)
    } catch (error) {
      this.dirty = true
      await rm(temp, { force: true }).catch(() => undefined)
      console.warn(`Could not save settings: ${(error as Error).message}`)
    } finally {
      this.writing = false
      if (this.rerun) this.save()
    }
  }

  /** Writes any unsaved change now. Only for quit, where an async write could be cut off. */
  flushSync(): void {
    if (this.timer) { clearTimeout(this.timer); this.timer = null }
    if (!this.dirty && !this.writing) return
    this.flushed += 1
    this.dirty = false
    this.rerun = false
    mkdirSync(dirname(this.filePath), { recursive: true })
    const temp = `${this.filePath}.sync.tmp`
    try {
      writeFileSync(temp, JSON.stringify(this.settings), 'utf8')
      renameWithRetry(temp, this.filePath)
    } catch (error) {
      rmSync(temp, { force: true })
      this.dirty = true
      throw new Error(`Could not save settings: ${(error as Error).message}`)
    }
  }

  private handleLoadError(error: unknown): string | null {
    const code = (error as NodeJS.ErrnoException).code
    if (code === 'ENOENT') return null
    const backup = `${this.filePath}.corrupt-${Date.now()}`
    try {
      renameSync(this.filePath, backup)
      return `Settings could not be read and were reset. The old file was kept as ${backup}.`
    } catch {
      return 'Settings could not be read and were reset.'
    }
  }
}
