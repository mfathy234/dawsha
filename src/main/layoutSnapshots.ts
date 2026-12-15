import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { LAYOUT_SNAPSHOT_INTERVAL, LAYOUT_SNAPSHOT_LIMIT, type LayoutSnapshot } from '../shared/layoutSnapshots'
import { migrateSettings } from '../shared/settingsSchema'
import type { Settings } from '../shared/types'

function validSnapshot(value: unknown): value is LayoutSnapshot {
  if (!value || typeof value !== 'object') return false
  const entry = value as Partial<LayoutSnapshot>
  return typeof entry.at === 'number' && Number.isFinite(entry.at) && entry.at >= 0
    && !!entry.workspace && Array.isArray(entry.workspace.panes)
}

export class LayoutSnapshotStore {
  private lastAt: number | null = null

  constructor(private readonly file: string) {}

  list(settings: Settings): LayoutSnapshot[] {
    let raw: unknown
    try { raw = JSON.parse(readFileSync(this.file, 'utf8')) }
    catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return []
      if (!(error instanceof SyntaxError)) throw error
      return this.backup()
    }
    if (!Array.isArray(raw) || !raw.every(validSnapshot)) return this.backup()
    return raw.map(entry => ({ at: entry.at, workspace: migrateSettings({ projects: settings.projects, workspace: entry.workspace }).workspace }))
      .sort((a, b) => b.at - a.at).slice(0, LAYOUT_SNAPSHOT_LIMIT)
  }

  capture(settings: Settings): void {
    if (!settings.agentStatus.layoutSnapshots || settings.workspace.panes.length === 0) return
    const at = Date.now()
    if (this.lastAt !== null && at - this.lastAt < LAYOUT_SNAPSHOT_INTERVAL) return
    const snapshots = this.list(settings)
    this.lastAt = snapshots[0]?.at ?? Number.NEGATIVE_INFINITY
    if (snapshots[0] && at - snapshots[0].at < LAYOUT_SNAPSHOT_INTERVAL) return
    const updated = [{ at, workspace: settings.workspace }, ...snapshots].slice(0, LAYOUT_SNAPSHOT_LIMIT)
    mkdirSync(dirname(this.file), { recursive: true })
    const temporary = `${this.file}.tmp`
    try {
      writeFileSync(temporary, JSON.stringify(updated), 'utf8')
      renameSync(temporary, this.file)
      this.lastAt = at
    } catch (error) {
      rmSync(temporary, { force: true })
      throw error
    }
  }

  private backup(): [] {
    renameSync(this.file, `${this.file}.corrupt-${Date.now()}`)
    return []
  }
}
