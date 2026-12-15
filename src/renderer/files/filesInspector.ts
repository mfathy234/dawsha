import { INSPECTOR_MIN_WIDTH, type InspectorTab } from '../../shared/filesLayout'
import type { FileCommit } from '../../shared/filePreview'
import type { LinkedRepo } from '../../shared/linkedRepos'
import { api } from '../api'
import { focusPane } from '../actions'
import { FileDoc } from './fileDoc'
import { type FilesTarget } from './filesActions'
import { loadSessionData, orderSessions } from './sessionTouch'
import { Inspector, type CommitsState } from './inspector'
import { openCommitDetails } from './commitDetails'
import { InFlight, LatestGate } from './asyncGuard'
import { filesLayout, updateLayout } from './filesPrefs'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'
import type { DocSet } from './filesModel'

export class FilesInspector {
  readonly fits = window.matchMedia(`(min-width: ${INSPECTOR_MIN_WIDTH}px)`)
  readonly view = new Inspector({
    tab: (tab) => this.setInspectorTab(tab),
    jump: (item) => this.m.active()?.editor?.reveal(item.from),
    focusSession: (paneId) => focusPane(paneId),
    hide: () => this.toggleInspector(),
    retryCommits: () => this.retryCommits(),
    openCommit: (commit) => { if (this.m.set) void openCommitDetails(this.m.set.folder, commit, this.m.active()?.path ?? null) }
  })
  private readonly commits = new Map<string, FileCommit[]>()
  private readonly commitErrors = new Set<string>()
  private readonly commitFlight = new InFlight<string>()
  private readonly touchGate = new LatestGate()

  clearCommits(): void {
    this.commits.clear()
  }

  cancel(): void {
    this.touchGate.cancel()
  }

  mount(): void {
    this.fits.addEventListener('change', () => this.applyInspector())
    this.view.setTab(filesLayout().inspector.tab)
    this.applyInspector()
  }

  constructor(private readonly ctx: FilesContext) {}

  private get m(): FilesModel {
    return this.ctx.m
  }

  inspectorShown(): boolean {
    return filesLayout().inspector.open && this.fits.matches
  }

  applyInspector(): void {
    this.ctx.el.classList.toggle('no-inspector', !this.inspectorShown())
    this.ctx.el.classList.toggle('no-explorer', !filesLayout().explorer.open)
    this.ctx.stage.renderBar()
  }

  toggleInspector(): void {
    const layout = updateLayout((current) => ({ ...current, inspector: { ...current.inspector, open: !current.inspector.open } }))
    this.applyInspector()
    if (!layout.inspector.open) this.ctx.bar.focusInspector()
  }

  toggleExplorer(): void {
    const layout = updateLayout((current) => ({ ...current, explorer: { ...current.explorer, open: !current.explorer.open } }))
    this.applyInspector()
    if (layout.explorer.open) this.ctx.explorer.focusLocation()
    else this.ctx.bar.focusExplorer()
  }

  setInspectorTab(tab: InspectorTab): void {
    updateLayout((layout) => ({ ...layout, inspector: { ...layout.inspector, tab } }))
    this.view.setTab(tab)
    if (tab === 'activity') void this.loadCommits()
  }

  commitsKeyFor(doc: FileDoc | null, set: DocSet | null): string | null {
    return doc && set ? `${set.folder}|${doc.path}` : null
  }

  async loadCommits(): Promise<void> {
    const doc = this.m.active()
    const set = this.m.set
    const key = this.commitsKeyFor(doc, set)
    if (!doc || !set || key === null || this.commits.has(key) || this.commitFlight.has(key)) return
    this.commitErrors.delete(key)
    await this.commitFlight.run(key, async () => {
      const result = await api.fileLog(set.folder, doc.path).catch(() => null)
      if (result?.ok) this.commits.set(key, result.commits)
      else this.commitErrors.add(key)
    })
    this.renderActivity()
  }

  retryCommits(): void {
    const key = this.commitsKeyFor(this.m.active(), this.m.set)
    if (key === null) return
    this.commitErrors.delete(key)
    this.renderActivity()
  }

  renderActivity(): void {
    const doc = this.m.active()
    const set = this.m.set
    const sessions = doc ? this.m.touches.get(doc.path) ?? [] : []
    const key = this.commitsKeyFor(doc, set)
    const commits: CommitsState = key === null ? null : this.commits.get(key) ?? (this.commitErrors.has(key) ? 'error' : null)
    this.view.renderActivity(!!doc, sessions, commits, !this.m.touchesLoaded)
    if (key !== null && commits === null && filesLayout().inspector.tab === 'activity') void this.loadCommits()
  }

  renderOutline(): void {
    const doc = this.m.active()
    this.view.renderOutline(doc?.status === 'ready' ? doc.outline() : [], !!doc, doc?.status === 'idle' || doc?.status === 'loading')
  }

  async refreshTouches(): Promise<void> {
    void this.ctx.shell.refreshCheckouts()
    const target = this.m.target
    if (!target) return
    const others = this.m.checkouts.map((entry) => entry.folder)
    const ticket = this.touchGate.begin()
    const data = await loadSessionData(target.projectId, target.folder, this.m.set?.prefix ?? '', others).catch(() => null)
    if (!ticket.current() || this.m.target !== target) return
    if (!data) {
      if (!this.m.touchesLoaded) this.ctx.explorer.setOpenStatus('error')
      return
    }
    this.m.touchesLoaded = true
    this.ctx.explorer.setOpenStatus('ready')
    this.m.touches = data.touches
    this.renderTouches()
    void this.refreshLinked(target, data.external)
  }

  async refreshLinked(target: FilesTarget, folders: string[]): Promise<void> {
    const key = `${target.projectId}|${folders.join('|')}`
    if (key === this.m.linkedKey) return
    let linked: LinkedRepo[] = []
    if (folders.length > 0) {
      try {
        linked = await api.linkedRepos(target.projectId, folders)
      } catch {
        return
      }
    }
    if (this.m.target !== target) return
    this.m.linkedKey = key
    this.m.linked = linked
  }

  renderTouches(): void {
    const rows = [...this.m.touches.entries()]
      .map(([path, sessions]) => ({ path, sessions: orderSessions(sessions.filter((session) => session.edits > 0)).map((session) => session.title) }))
      .filter((row) => row.sessions.length > 0)
      .sort((a, b) => a.path.localeCompare(b.path))
    this.ctx.explorer.setOpenInSessions(rows)
    this.renderActivity()
    this.ctx.review.syncAnnotations()
  }
}
