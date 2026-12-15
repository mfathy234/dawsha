import { coveredPercent } from '../../../shared/testCoverage'
import type { TestCase, TestCoverageLine } from '../../../shared/testingIpc'
import { scanTests, scannedId, csharpNamespace } from '../../../shared/testScan'
import { h } from '../../dom'
import type { FileEditor } from '../editorApi'
import type { EditorDecoration } from '../editorApi'
import { onEditorChange } from '../editorHooks'
import type { TestResult } from '../../../shared/testingIpc'
import type { TestSession } from './testSession'

export interface GutterHost {
  editor(): FileEditor | null
  activePath(): string | null
  say(text: string): void
}

const DEBOUNCE_MS = 150

/** Draws run icons, pass or fail marks, coverage and the inline failure for the file in view. Idle while the Tests view is hidden. */
export class TestGutter {
  private stopEditor: (() => void) | null = null
  private stopSession: (() => void) | null = null
  private timer = 0
  private editor: FileEditor | null = null
  private stopClick: (() => void) | null = null
  private zoneDisposers: Array<() => void> = []
  private lines = new Map<number, string>()
  private token = 0

  constructor(private readonly host: GutterHost, private readonly session: TestSession, private readonly onRun: (ids: string[]) => void, private readonly onDebug: (id: string) => void) {}

  /** Starts or stops following the editor. */
  setActive(active: boolean): void {
    if (active && !this.stopEditor) {
      this.stopEditor = onEditorChange(() => this.schedule())
      this.stopSession = this.session.onChange(() => this.schedule())
      this.schedule()
    }
    if (!active) {
      this.stopEditor?.()
      this.stopEditor = null
      this.stopSession?.()
      this.stopSession = null
      window.clearTimeout(this.timer)
      this.clear()
    }
  }

  schedule(): void {
    window.clearTimeout(this.timer)
    this.timer = window.setTimeout(() => void this.refresh(), DEBOUNCE_MS)
  }

  private clear(): void {
    const editor = this.editor ?? this.host.editor()
    editor?.setDecorations('tests', [])
    editor?.setDecorations('coverage', [])
    for (const dispose of this.zoneDisposers) dispose()
    this.zoneDisposers = []
    this.stopClick?.()
    this.stopClick = null
    this.editor = null
    this.lines.clear()
  }

  async refresh(): Promise<void> {
    const editor = this.host.editor()
    const path = this.host.activePath()
    const mine = ++this.token
    if (editor !== this.editor) {
      this.clear()
      this.editor = editor
      this.stopClick = editor?.onGutterClick((line, kind, event) => this.onClick(line, kind, event)) ?? null
    }
    if (!editor || !path) return
    const text = editor.docText()
    const known = this.session.model.count
    this.session.model.setScanned(path, text)
    if (this.session.model.count !== known) this.session.emit()
    const namespace = /\.cs$/i.test(path) ? csharpNamespace(text) : ''
    const tests: EditorDecoration[] = []
    this.lines.clear()
    const failures: Array<{ line: number; test: TestCase; result: TestResult }> = []
    for (const found of scanTests(text, path)) {
      const id = this.resolveId(scannedId(found, path, namespace), found.name, path)
      const status = this.session.model.statusOf(id)
      const kind = status === 'pass' ? 'test-pass' : status === 'fail' ? 'test-fail' : 'test-run'
      this.lines.set(found.line, id)
      tests.push({ line: found.line, kind, hover: status === 'fail' ? `Run ${found.name} again` : `Run ${found.name}` })
      const result = this.session.model.resultOf(id)
      const test = this.session.model.get(id)
      if (result?.outcome === 'fail' && test) failures.push({ line: found.line, test, result })
    }
    editor.setDecorations('tests', tests)
    this.drawZones(editor, path, failures)
    const coverage = await this.session.coverageOf(path)
    if (mine !== this.token) return
    const marks = coverage ? coverageMarks(coverage) : []
    const percent = coverage && coverage.length ? coveredPercent(coverage) : null
    if (percent !== this.session.model.coveredPercent) {
      this.session.model.coveredPercent = percent
      this.session.emit()
    }
    editor.setDecorations('coverage', marks)
  }

  private resolveId(scanned: string, name: string, path: string): string {
    if (this.session.model.get(scanned)) return scanned
    const match = this.session.model.tests().find((test) => test.file === path && test.name === name)
    return match?.id ?? scanned
  }

  private drawZones(editor: FileEditor, path: string, failures: Array<{ line: number; test: TestCase; result: TestResult }>): void {
    for (const dispose of this.zoneDisposers) dispose()
    this.zoneDisposers = []
    for (const { line, test, result } of failures) {
      const where = result.file === path && result.line ? result.line : line
      const element = failureZone(test, result, () => this.onRun([test.id]), () => this.onDebug(test.id))
      this.zoneDisposers.push(editor.addZone(where, element, 132))
    }
  }

  private onClick(line: number, kind: string | null, event: MouseEvent): void {
    const id = this.lines.get(line)
    if (!id || !kind?.startsWith('test-')) return
    event.preventDefault()
    if (event.altKey) this.onDebug(id)
    else this.onRun([id])
  }

  dispose(): void {
    this.setActive(false)
  }
}

export function coverageMarks(lines: readonly TestCoverageLine[]): EditorDecoration[] {
  return lines.map((row) => ({
    line: row.line,
    kind: row.hits === 0 ? 'coverage-miss' : row.partial ? 'coverage-partial' : 'coverage-hit',
    after: undefined,
    hover: row.hits === 0 ? 'Never runs in any test' : row.partial ? 'One branch not covered' : `Run ${row.hits} time${row.hits === 1 ? '' : 's'}`
  }))
}

export function failureZone(test: TestCase, result: TestResult, rerun: () => void, debug: () => void): HTMLElement {
  const detail = h('div', { class: 'tests-zone-detail' }, result.message?.split('\n')[0] ?? 'The test failed.')
  const expected = result.expected !== undefined || result.actual !== undefined
    ? h('div', { class: 'tests-zone-values' }, h('b', {}, 'Expected'), h('span', {}, result.expected ?? ''), h('b', {}, 'Actual'), h('span', {}, result.actual ?? ''))
    : null
  return h('div', { class: 'tests-zone', role: 'group', 'aria-label': `${test.name} failed` },
    h('div', { class: 'tests-zone-title' }, h('b', {}, `${test.name} failed`), `${result.ms} ms`),
    detail, expected,
    result.stack ? h('pre', { class: 'tests-zone-stack' }, result.stack.split('\n').slice(0, 6).join('\n')) : null,
    h('div', { class: 'tests-zone-actions' },
      h('button', { class: 'btn small', type: 'button', onClick: debug }, 'Debug test'),
      h('button', { class: 'btn small', type: 'button', onClick: rerun }, 'Rerun')))
}
