import { h, icon } from '../../dom'
import { ICONS } from '../../icons'
import { breakable } from '../breakable'
import type { SideView, SideViewHost } from '../sideViewRegistry'
import { debugTest } from './debugTest'
import { TestGutter } from './testGutter'
import type { TestNode, TestStatus } from './testModel'
import { testSession } from './sharedSession'
import type { TestSession } from './testSession'
import './testsView.css'

const ROW_HEIGHT = 26
const LINE_HEIGHT = 16
const ROW_PAD = 10
const CHAR_WIDTH = 7.4
const FIXED_WIDTH = 124
const MAX_LINES = 3
const OVERSCAN = 8
const FILTER_DELAY_MS = 150

interface Row {
  node: TestNode
  depth: number
}

const STATUS_LABEL: Record<TestStatus, string> = { pass: 'Passed', fail: 'Failed', skip: 'Skipped', run: 'Running', queued: 'Queued', none: 'Not run' }
const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`

const nodes = (items: Array<Node | null>): Node[] => items.filter((item): item is Node => item !== null)

function statusMark(status: TestStatus): HTMLElement {
  const mark = h('span', { class: `tst ${status}`, title: STATUS_LABEL[status], 'data-status': status })
  if (status === 'pass') mark.append(icon(ICONS.circleCheck))
  else if (status === 'fail') mark.append(icon(ICONS.circleAlert))
  else if (status === 'skip') mark.append(icon(ICONS.minus))
  else if (status === 'run') mark.classList.add('spin')
  else if (status === 'queued') mark.append(icon(ICONS.timer))
  return mark
}

/** The Tests side view: header actions, filter, a virtualized tree of what the project declares, results and a summary. */
export class TestsView implements SideView {
  readonly id = 'tests'
  readonly label = 'Tests'
  readonly el = h('div', { class: 'tests-view', id: 'files-tests', hidden: true })
  private readonly session: TestSession
  private readonly gutter: TestGutter
  private readonly runAll = h('button', { class: 'icon-btn', type: 'button', id: 'tests-run-all', title: 'Run all tests', 'aria-label': 'Run all tests', onClick: () => void this.session.run('all') }, icon(ICONS.play))
  private readonly runFailed = h('button', { class: 'icon-btn', type: 'button', id: 'tests-run-failed', title: 'Run failed tests', 'aria-label': 'Run failed tests', onClick: () => void this.session.runFailed() }, icon(ICONS.replay))
  private readonly refreshButton = h('button', { class: 'icon-btn', type: 'button', id: 'tests-refresh', title: 'Refresh tests', 'aria-label': 'Refresh tests', onClick: () => void this.session.refresh() }, icon(ICONS.refresh))
  private readonly stopButton = h('button', { class: 'btn small', type: 'button', id: 'tests-stop', hidden: true, onClick: () => this.session.cancel() }, 'Stop')
  private readonly coverage = h('button', { class: 'btn small', type: 'button', id: 'tests-coverage', 'aria-pressed': 'false', onClick: () => this.session.setCoverage(!this.session.coverageOn) }, icon(ICONS.chart), 'Coverage')
  private readonly count = h('span', { class: 'tests-count', id: 'tests-count' })
  private readonly filter = h('input', { class: 'tests-filter', id: 'tests-filter', type: 'text', placeholder: 'Filter tests', 'aria-label': 'Filter tests' })
  private readonly rerun = h('button', { class: 'toggle', type: 'button', id: 'tests-rerun', role: 'switch', 'aria-label': 'Rerun on save', 'aria-checked': 'false', onClick: () => this.session.setRerunOnSave(!this.session.rerunOnSave) })
  private readonly hint = h('div', { class: 'tests-hint', id: 'tests-hint' })
  private readonly message = h('div', { class: 'tests-message', id: 'tests-message', role: 'status', hidden: true })
  private readonly scroller = h('div', { class: 'tests-scroll', id: 'tests-tree', role: 'tree', 'aria-label': 'Tests', tabindex: '0' })
  private readonly spacer = h('div', { class: 'tests-spacer' })
  private readonly detail = h('div', { class: 'tests-detail', id: 'tests-detail', hidden: true })
  private readonly summary = h('div', { class: 'tests-summary', id: 'tests-summary' })
  private readonly collapsed = new Set<string>()
  private rows: Row[] = []
  private offsets: number[] = [0]
  private selected = ''
  private filterText = ''
  private filterTimer = 0
  private paintFrame = 0
  private active = false
  private firstShow = true

  constructor(private readonly host: SideViewHost) {
    this.session = testSession(() => host.folder())
    this.gutter = new TestGutter({ editor: () => host.editor(), activePath: () => host.activePath(), say: (text) => host.say(text) }, this.session, (ids) => void this.session.run(ids), (id) => void this.debug([id]))
    this.scroller.append(this.spacer)
    this.el.append(
      h('div', { class: 'tests-head' }, h('b', {}, 'Tests'), h('span', { class: 'grow' }), this.runAll, this.runFailed, this.refreshButton),
      h('div', { class: 'tests-tools' }, this.coverage, this.stopButton, h('span', { class: 'grow' }), this.count),
      h('div', { class: 'tests-body' },
        this.filter,
        h('div', { class: 'tests-row-switch' }, h('span', {}, 'Rerun on save'), this.rerun),
        this.hint, this.message, this.scroller, this.detail),
      this.summary)
    this.filter.addEventListener('input', () => {
      window.clearTimeout(this.filterTimer)
      this.filterTimer = window.setTimeout(() => {
        this.filterText = this.filter.value
        this.paint()
      }, FILTER_DELAY_MS)
    })
    this.scroller.addEventListener('scroll', () => this.schedulePaint(), { passive: true })
    new ResizeObserver(() => this.schedulePaint()).observe(this.scroller)
    this.scroller.addEventListener('keydown', (event) => this.onKey(event))
    this.session.onChange(() => {
      this.schedulePaint()
      if (!this.active && !this.session.model.running) this.session.listen(false)
    })
    this.paint()
  }

  activate(active: boolean): void {
    this.active = active
    if (active) {
      this.session.syncFolder()
      this.session.listen(true)
      this.firstShow = false
    } else if (!this.session.model.running) this.session.listen(false)
    this.gutter.setActive(active)
    this.paint()
  }

  private schedulePaint(): void {
    if (this.paintFrame) return
    this.paintFrame = requestAnimationFrame(() => {
      this.paintFrame = 0
      this.paint()
    })
  }

  private flatten(): Row[] {
    const rows: Row[] = []
    const visit = (node: TestNode, depth: number): void => {
      rows.push({ node, depth })
      if (node.kind !== 'test' && !this.collapsed.has(node.key)) for (const child of node.children) visit(child, depth + 1)
    }
    for (const root of this.session.model.tree(this.filterText)) visit(root, 0)
    return rows
  }

  private paint(): void {
    if (!this.active && !this.firstShow && this.el.hidden) return
    const model = this.session.model
    this.rows = this.flatten()
    const summary = model.summary()
    this.runAll.disabled = model.running
    this.runFailed.disabled = model.running || model.failedIds().length === 0
    this.stopButton.hidden = !model.running
    this.coverage.setAttribute('aria-pressed', String(this.session.coverageOn))
    this.rerun.setAttribute('aria-checked', String(this.session.rerunOnSave))
    this.count.textContent = this.session.coverageOn && model.coveredPercent !== null ? `${plural(model.count, 'test')} · ${model.coveredPercent}% of lines` : plural(model.count, 'test')
    this.hint.textContent = this.session.rerunOnSave ? 'Saving a file reruns its tests, or the last run when it is a source file.' : 'Off. Use Run all or the icons beside each test.'
    this.message.hidden = !(model.error || model.note || model.rerunNote)
    this.message.textContent = model.error || model.note || model.rerunNote
    this.message.classList.toggle('bad', model.error !== '')
    this.measureRows()
    this.spacer.style.height = `${this.offsets[this.rows.length]}px`
    this.paintRows()
    this.paintDetail()
    this.paintSummary(summary)
    this.scroller.classList.toggle('empty', this.rows.length === 0)
    this.scroller.dataset.empty = this.rows.length === 0 ? (model.count === 0 ? 'No tests yet. Open a test file to see its tests here, or press Refresh to list them with the project’s own runner.' : 'No test matches this filter.') : ''
  }

  /** A row is as tall as its name needs at the column's width, estimated so the list can stay virtual. */
  private measureRows(): void {
    const width = this.scroller.clientWidth || 260
    const offsets = [0]
    for (const { node, depth } of this.rows) {
      const chars = Math.max(8, Math.floor((width - FIXED_WIDTH - depth * 14) / CHAR_WIDTH))
      const lines = Math.min(MAX_LINES, Math.max(1, Math.ceil(node.label.length / chars)))
      offsets.push(offsets[offsets.length - 1] + (lines === 1 ? ROW_HEIGHT : lines * LINE_HEIGHT + ROW_PAD))
    }
    this.offsets = offsets
  }

  private rowAt(y: number): number {
    let low = 0
    let high = this.rows.length - 1
    while (low < high) {
      const mid = (low + high + 1) >> 1
      if (this.offsets[mid] <= y) low = mid
      else high = mid - 1
    }
    return Math.max(0, low)
  }

  private paintRows(): void {
    const top = this.scroller.scrollTop
    const height = this.scroller.clientHeight || 260
    const first = Math.max(0, this.rowAt(top) - OVERSCAN)
    const last = Math.min(this.rows.length, this.rowAt(top + height) + 1 + OVERSCAN)
    const existing = new Map<string, HTMLElement>()
    for (const child of Array.from(this.scroller.children) as HTMLElement[]) if (child !== this.spacer && child.dataset.rowKey) existing.set(child.dataset.rowKey, child)
    const keep = new Set<string>()
    for (let index = first; index < last; index++) {
      const { node, depth } = this.rows[index]
      keep.add(node.key)
      const row = existing.get(node.key) ?? this.createRow()
      this.fillRow(row, node, depth, index)
      if (!row.parentElement) this.scroller.append(row)
    }
    for (const [key, row] of existing) if (!keep.has(key)) row.remove()
  }

  private createRow(): HTMLElement {
    return h('div', { class: 'tests-row', role: 'treeitem', tabindex: '-1' })
  }

  private fillRow(row: HTMLElement, node: TestNode, depth: number, index: number): void {
    row.dataset.rowKey = node.key
    row.title = node.test ? `${node.test.group ? `${node.test.group} > ` : ''}${node.label}` : node.label
    row.dataset.testId = node.kind === 'test' ? node.key : ''
    row.dataset.kind = node.kind
    row.dataset.status = node.status
    row.style.top = `${this.offsets[index]}px`
    row.style.height = `${this.offsets[index + 1] - this.offsets[index]}px`
    row.style.setProperty('--depth', String(depth))
    row.classList.toggle('picked', node.key === this.selected)
    row.setAttribute('aria-selected', String(node.key === this.selected))
    const signature = `${this.offsets[index + 1] - this.offsets[index]}|${node.label}|${node.status}|${node.ms ?? ''}|${this.collapsed.has(node.key)}|${this.session.model.running}`
    if ((row as HTMLElement & { sig?: string }).sig === signature) return
    ;(row as HTMLElement & { sig?: string }).sig = signature
    const open = node.kind !== 'test' && !this.collapsed.has(node.key)
    const run = h('button', { class: 'icon-btn tests-run', type: 'button', title: `Run ${node.label}`, 'aria-label': `Run ${node.label}`, disabled: this.session.model.running, onClick: (event: Event) => { event.stopPropagation(); void this.session.run(node.ids) } }, icon(ICONS.play))
    row.replaceChildren(
      node.kind === 'test' ? h('span', { class: 'tests-chev' }) : h('span', { class: `tests-chev${open ? ' open' : ''}` }, icon(ICONS.chevronRight)),
      node.kind === 'test' ? statusMark(node.status) : node.status === 'fail' || node.status === 'run' ? statusMark(node.status) : h('span', { class: 'tst none' }),
      h('span', { class: 'tests-name', title: node.label }, ...breakable(node.label)),
      h('span', { class: 'tests-ms' }, node.ms !== undefined && node.status !== 'none' ? `${node.ms} ms` : ''),
      run)
    row.onclick = () => this.onRowClick(node)
    row.ondblclick = () => this.onRowOpen(node)
  }

  private onRowOpen(node: TestNode): void {
    if (node.kind === 'test' && node.test?.file) this.host.openAt(node.test.file, node.test.line)
  }

  private onRowClick(node: TestNode): void {
    this.selected = node.key
    if (node.kind === 'test') void this.session.run([node.key])
    else if (this.collapsed.has(node.key)) this.collapsed.delete(node.key)
    else this.collapsed.add(node.key)
    this.paint()
  }

  private onKey(event: KeyboardEvent): void {
    const at = this.rows.findIndex((row) => row.node.key === this.selected)
    const move = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (move) {
      event.preventDefault()
      const next = this.rows[Math.max(0, Math.min(this.rows.length - 1, at + move))]
      if (!next) return
      this.selected = next.node.key
      const nextAt = this.rows.indexOf(next)
      this.scroller.scrollTop = Math.max(0, Math.min(this.scroller.scrollTop, this.offsets[nextAt]), this.offsets[nextAt + 1] - this.scroller.clientHeight)
      this.paint()
      return
    }
    const node = this.rows[at]?.node
    if (event.key === 'Enter' && node) {
      event.preventDefault()
      this.onRowClick(node)
    }
  }

  private paintDetail(): void {
    const result = this.selected ? this.session.model.resultOf(this.selected) : undefined
    const test = this.selected ? this.session.model.get(this.selected) : undefined
    this.detail.hidden = !(result && test && result.outcome === 'fail')
    if (this.detail.hidden || !result || !test) return
    this.detail.replaceChildren(...nodes([
      h('div', { class: 'tests-detail-title' }, h('b', { title: test.name }, ...breakable(`${test.name} failed`)), `${result.ms} ms`),
      h('div', { class: 'tests-detail-text' }, result.message?.split('\n')[0] ?? ''),
      result.expected !== undefined || result.actual !== undefined ? h('div', { class: 'tests-zone-values' }, h('b', {}, 'Expected'), h('span', {}, result.expected ?? ''), h('b', {}, 'Actual'), h('span', {}, result.actual ?? '')) : null,
      result.stack ? h('pre', { class: 'tests-zone-stack' }, result.stack.split('\n').slice(0, 8).join('\n')) : null,
      h('div', { class: 'tests-zone-actions' },
        h('button', { class: 'btn small', type: 'button', onClick: () => void this.debug([test.id]) }, 'Debug test'),
        h('button', { class: 'btn small', type: 'button', onClick: () => void this.session.run([test.id]) }, 'Rerun'),
        test.file && !result.file ? h('button', { class: 'btn small', type: 'button', onClick: () => this.host.openAt(test.file as string, test.line) }, 'Go to test') : null,
        result.file ? h('button', { class: 'btn small', type: 'button', onClick: () => this.host.openAt(result.file as string, result.line) }, `Go to ${result.file.replace(/^.*\//, '')}:${result.line ?? 1}`) : null)
    ]))
  }

  private paintSummary(summary: ReturnType<TestSession['model']['summary']>): void {
    this.summary.replaceChildren(...nodes([
      summary.active ? h('span', { class: 'tests-running' }, h('span', { class: 'tst spin' }), h('b', {}, `Running ${summary.active}`)) : null,
      h('span', {}, h('b', { id: 'tests-pass' }, String(summary.pass)), ' passed'),
      h('span', {}, h('b', { id: 'tests-fail', class: summary.fail ? 'red' : '' }, String(summary.fail)), ' failed'),
      h('span', {}, h('b', { id: 'tests-skip' }, String(summary.skip)), ' skipped'),
      h('span', {}, `${(summary.ms / 1000).toFixed(2)} s`)
    ]))
  }

  private async debug(ids: string[]): Promise<void> {
    const folder = this.host.folder()
    const { tests } = this.session.model.resolve(ids)
    if (!folder || !tests.length) return
    const ok = await debugTest({ folder, framework: tests[0].framework, tests })
    if (ok !== true) this.host.say(typeof ok === 'string' ? ok : 'Debugging a test needs the debugger, which is not ready in this build.')
  }
}
