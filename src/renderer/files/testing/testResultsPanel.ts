import { h } from '../../dom'
import type { PanelExtra } from '../bottomPanel'
import type { PanelHost } from '../panelRegistry'
import { testSession } from './sharedSession'
import type { TestSession } from './testSession'
import './testsView.css'

/** The Test results tab of the bottom panel: each failure of the last run as log lines, then the totals. */
export class TestResultsPanel implements PanelExtra {
  readonly id = 'test-results'
  readonly label = 'Test results'
  readonly el = h('div', { class: 'tests-results', id: 'files-test-results', role: 'tabpanel', hidden: true })
  private readonly session: TestSession
  private stop: (() => void) | null = null
  private frame = 0

  constructor(private readonly host: PanelHost) {
    this.session = testSession(() => host.folder())
  }

  activate(active: boolean): void {
    this.stop?.()
    this.stop = null
    if (!active) return
    this.stop = this.session.onChange(() => this.schedule())
    this.paint()
  }

  private schedule(): void {
    if (this.frame) return
    this.frame = requestAnimationFrame(() => {
      this.frame = 0
      this.paint()
    })
  }

  private paint(): void {
    const model = this.session.model
    const summary = model.summary()
    const lines: HTMLElement[] = []
    const total = h('div', { class: 'tests-log-total' }, `${summary.pass} passed, ${summary.fail} failed, ${summary.skip} skipped in ${(summary.ms / 1000).toFixed(2)} s`)
    for (const { test, result } of model.failures()) {
      const header = h('div', { class: 'tests-log-line' }, h('span', { class: 'tests-log-fail' }, 'Failed'), ` ${test.name} [${result.ms} ms]`)
      if (result.file) {
        header.classList.add('link')
        header.addEventListener('click', () => this.host.open(result.file as string, result.line ?? 1))
      }
      lines.push(header)
      for (const text of [result.message?.split('\n')[0], result.expected !== undefined ? `  Expected: ${result.expected}` : '', result.actual !== undefined ? `  Actual:   ${result.actual}` : '', ...(result.stack ?? '').split('\n').slice(0, 4)]) {
        if (text?.trim()) lines.push(h('div', { class: 'tests-log-line muted' }, text))
      }
    }
    if (!lines.length) lines.push(h('div', { class: 'tests-log-line muted' }, summary.pass + summary.skip > 0 ? 'No failures in the last run.' : 'Run the tests to see their results here.'))
    this.el.replaceChildren(total, h('div', { class: 'tests-log' }, ...lines))
  }
}
