import { api } from '../../api'
import type { TestCoverageLine, TestEvent, TestRunRequest } from '../../../shared/testingIpc'
import { normalizeFolder } from '../../../shared/folderKey'
import { saveSettings } from '../../actions'
import { store } from '../../state'
import { TestModel } from './testModel'

const RERUN_DELAY_MS = 800
const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`

export interface TestSessionHost {
  folder(): string | null
}

let runCounter = 0

/** The Tests view's state and its link to main: discovery, runs, results, coverage and rerun on save. */
export class TestSession {
  readonly model = new TestModel()
  private readonly listeners = new Set<() => void>()
  private readonly coverageCache = new Map<string, { lines: TestCoverageLine[]; generation: number } | null>()
  private generation = 0
  private lastRun: 'all' | string[] = []
  private coverageRun: 'all' | string[] = []
  private runFolder: string | null = null
  private stopEvents: (() => void) | null = null
  private stopWatch: (() => void) | null = null
  private rerunTimer = 0
  private folder: string | null = null

  constructor(private readonly host: TestSessionHost) {}

  get coverageOn(): boolean {
    return store.state.settings.filesTesting.coverage
  }

  get rerunOnSave(): boolean {
    return store.state.settings.filesTesting.rerunOnSave
  }

  setCoverage(on: boolean): void {
    this.save({ coverage: on })
    this.emit()
  }

  setRerunOnSave(on: boolean): void {
    this.save({ rerunOnSave: on })
    this.listen(true)
    this.emit()
  }

  private save(change: Partial<{ coverage: boolean; rerunOnSave: boolean }>): void {
    const next = { ...store.state.settings.filesTesting, ...change }
    store.set((state) => ({ ...state, settings: { ...state.settings, filesTesting: next } }))
    void saveSettings({ filesTesting: next })
  }

  onChange(cb: () => void): () => void {
    this.listeners.add(cb)
    return () => this.listeners.delete(cb)
  }

  emit(): void {
    for (const listener of this.listeners) listener()
  }

  /** Subscribes to main's run events and, with rerun on save, the file watcher. Called when the view is shown; `active` false stops listening. */
  listen(active: boolean): void {
    if (active && !this.stopEvents) this.stopEvents = api.testing.onEvent((event) => this.onEvent(event))
    if (!active) {
      this.stopEvents?.()
      this.stopEvents = null
    }
    const watch = active && this.rerunOnSave
    if (watch && !this.stopWatch) this.stopWatch = api.onFilesChanged((folder, paths) => this.onFiles(folder, paths))
    if (!watch) {
      this.stopWatch?.()
      this.stopWatch = null
      window.clearTimeout(this.rerunTimer)
    }
  }

  /** Forgets everything when the project changes. */
  syncFolder(): boolean {
    const folder = this.host.folder()
    // The same folder can arrive spelled with other slashes or case: only a real change of project forgets the tests.
    if (folder === this.folder || (folder !== null && this.folder !== null && normalizeFolder(folder) === normalizeFolder(this.folder))) { this.folder = folder; return false }
    this.folder = folder
    this.resetRerun()
    this.model.reset()
    this.coverageCache.clear()
    this.emit()
    return true
  }

  private resetRerun(): void {
    window.clearTimeout(this.rerunTimer)
    this.lastRun = []
    this.coverageRun = []
    this.runFolder = null
  }

  async refresh(): Promise<void> {
    const folder = this.host.folder()
    if (!folder || this.model.refreshing) return
    this.model.refreshing = true
    this.model.error = ''
    this.emit()
    const found = await api.testing.discover({ folder }).catch((error: Error) => ({ ok: false as const, error: error.message }))
    this.model.refreshing = false
    if (found.ok) {
      this.model.setAuthoritative(found.tests)
      this.model.note = found.truncated ? 'Only the first tests are listed.' : found.tests.length ? '' : 'No tests were found in this project.'
    } else this.model.error = found.error
    this.emit()
  }

  async run(ids: readonly string[] | 'all', note = ''): Promise<void> {
    const folder = this.host.folder()
    if (!folder || this.model.running) return
    const all = ids === 'all'
    const resolved = this.model.resolve(all ? this.model.tests().map((test) => test.id) : ids)
    if (!all && !resolved.tests.length) return
    const request: TestRunRequest = { folder, runId: `run-${Date.now()}-${++runCounter}`, scope: all ? { kind: 'all' } : { kind: 'ids', ids: resolved.tests.map((test) => test.id) }, coverage: this.coverageOn, tests: resolved.tests, wholeFiles: resolved.wholeFiles }
    this.runFolder = folder
    this.lastRun = all ? 'all' : resolved.tests.map((test) => test.id)
    if (request.coverage) this.coverageRun = this.lastRun
    this.model.rerunNote = note
    this.listen(true)
    this.model.begin(request.runId, resolved.tests.map((test) => test.id))
    this.model.note = ''
    this.emit()
    const started = await api.testing.run(request).catch((error: Error) => ({ ok: false as const, error: error.message }))
    if (!started.ok) {
      this.model.finish()
      this.model.error = started.error
      this.emit()
    }
  }

  runFailed(): Promise<void> {
    return this.run(this.model.failedIds())
  }

  cancel(): void {
    if (this.model.runId) void api.testing.cancel(this.model.runId)
  }

  private onEvent(event: TestEvent): void {
    if (event.runId !== this.model.runId) return
    if (event.found) this.model.addFound(event.found)
    if (event.results) this.model.applyResults(event.results)
    if (event.note) this.model.note = event.note
    if (event.done) {
      this.model.finish()
      this.generation++
      this.coverageCache.clear()
      this.model.note = event.done.cancelled ? 'Stopped.' : ''
      if (event.done.error) this.model.error = event.done.error
    }
    this.emit()
  }

  private onFiles(eventFolder: string, paths: string[]): void {
    if (!this.rerunOnSave) return
    const folder = this.host.folder()
    if (!folder || normalizeFolder(eventFolder) !== normalizeFolder(folder)) return
    this.syncFolder()
    window.clearTimeout(this.rerunTimer)
    this.rerunTimer = window.setTimeout(() => {
      if (this.host.folder() !== folder) return
      void this.rerunFor(folder, paths.map((path) => path.replace(/\\/g, '/')))
    }, RERUN_DELAY_MS)
  }

  /** Picks what a save reruns: the file's own tests, else the tests that cover it (by coverage data), else the last run. */
  private async rerunFor(folder: string, paths: string[]): Promise<void> {
    if (this.model.running) return
    for (const path of paths) {
      const own = this.model.idsInFile(path)
      if (own.length) return void (await this.run(own, `Ran ${plural(own.length, 'test')} in ${path}`))
    }
    const path = paths.find((candidate) => !paths.some((other) => other.startsWith(`${candidate}/`))) ?? paths[0]
    if (!path) return
    const covered = await this.hasCoverage(path)
    if (this.host.folder() !== folder) return
    const last = this.runFolder !== folder ? [] : covered ? this.coverageRun : this.lastRun
    const ids = last === 'all' ? 'all' : last.length ? last : this.model.failedIds()
    if (ids !== 'all' && !ids.length) return
    const count = ids === 'all' ? this.model.count : ids.length
    await this.run(ids, covered ? `Ran ${plural(count, 'test')} that cover ${path}` : `No coverage data for ${path}, ran ${ids === 'all' ? 'all tests' : plural(count, 'test')} from the last run`)
  }

  private async hasCoverage(path: string): Promise<boolean> {
    const folder = this.host.folder()
    if (!folder) return false
    const result = await api.testing.coverage({ folder, path }).catch(() => null)
    return result?.ok === true && result.lines.some((line) => line.hits > 0)
  }

  /** Coverage of one file from the last run, fetched once per run and file. Null when there is none. */
  async coverageOf(path: string): Promise<TestCoverageLine[] | null> {
    const folder = this.host.folder()
    if (!folder || !this.coverageOn) return null
    const known = this.coverageCache.get(path)
    if (known !== undefined) return known ? known.lines : null
    const result = await api.testing.coverage({ folder, path }).catch(() => null)
    const lines = result?.ok ? result.lines : null
    this.coverageCache.set(path, lines ? { lines, generation: this.generation } : null)
    return lines
  }

  dispose(): void {
    this.listen(false)
    this.listeners.clear()
  }
}
