import { h, icon } from '../../dom'
import type { PanelExtra } from '../bottomPanel'
import type { LspApi } from '../../../shared/lspIpc'
import { SEVERITY_ICON, SEVERITY_WORD } from '../problemsPane'
import { buildRows, visibleWindow, type ProblemFilter, type ProblemRow } from './lspRows'
import { ServerNotice } from './serverNotice'
import type { LspStore } from './lspStore'
import './lsp.css'

export interface LspProblemsHooks {
  folder(): string | null
  open(path: string, line: number): void
}

export const ROW_HEIGHT = 30
const FALLBACK_HEIGHT = 360
const FILTERS: ReadonlyArray<{ id: ProblemFilter; label: string }> = [{ id: 'all', label: 'All' }, { id: 'error', label: 'Errors' }, { id: 'warning', label: 'Warnings' }]
const plural = (count: number, word: string): string => `${count} ${word}${count === 1 ? '' : 's'}`
const baseName = (path: string): string => path.split('/').pop() ?? path

/** The live Problems tab: what the language servers report for the files open in them, windowed so thousands of rows stay cheap. */
export class LspProblemsPane implements PanelExtra {
  readonly id = 'lsp'
  readonly label = 'Problems'
  readonly joinsProblems = true
  readonly el = h('div', { class: 'lsp-problems', id: 'lsp-problems', role: 'tabpanel', hidden: true })
  private readonly summary = h('span', { class: 'lsp-problems-summary', id: 'lsp-problems-summary' })
  private readonly filterButtons = new Map<ProblemFilter, HTMLElement>()
  private readonly empty = h('p', { class: 'files-side-empty', id: 'lsp-problems-empty' }, 'No problems. Errors and warnings from the language servers show here for the files you open.')
  private readonly spacer = h('div', { class: 'lsp-spacer' })
  private readonly list = h('div', { class: 'lsp-list', role: 'list' }, this.spacer)
  private readonly notices: ServerNotice
  private readonly pool: HTMLElement[] = []
  private rows: ProblemRow[] = []
  private filter: ProblemFilter = 'all'
  private active = false
  private frame = 0
  private off: (() => void) | null = null

  constructor(private readonly hooks: LspProblemsHooks, private readonly store: LspStore, api: () => LspApi) {
    this.notices = new ServerNotice(store, api, hooks.folder)
    const filters = h('div', { class: 'lsp-filters', role: 'group', 'aria-label': 'Show' }, ...FILTERS.map((entry) => {
      const button = h('button', { class: 'btn small lsp-filter', type: 'button', 'data-filter': entry.id, 'aria-pressed': entry.id === 'all' ? 'true' : 'false', onClick: () => this.setFilter(entry.id) }, entry.label)
      this.filterButtons.set(entry.id, button)
      return button
    }))
    this.el.append(this.notices.el, h('div', { class: 'lsp-problems-head' }, this.summary, filters), this.empty, this.list)
    this.list.addEventListener('scroll', () => this.schedule())
    this.list.addEventListener('click', (event) => this.onClick(event))
    this.draw()
  }

  get count(): number {
    return this.rows.filter((row) => row.kind === 'problem').length
  }

  activate(active: boolean): void {
    this.active = active
    this.off?.()
    this.off = null
    if (!active) {
      cancelAnimationFrame(this.frame)
      this.frame = 0
      this.notices.detach()
      return
    }
    this.off = this.store.subscribe(() => this.schedule())
    this.notices.attach()
    this.draw()
  }

  private setFilter(filter: ProblemFilter): void {
    this.filter = filter
    for (const [id, button] of this.filterButtons) button.setAttribute('aria-pressed', String(id === filter))
    this.list.scrollTop = 0
    this.draw()
  }

  private schedule(): void {
    if (!this.active || this.frame) return
    this.frame = requestAnimationFrame(() => { this.frame = 0; this.draw() })
  }

  private draw(): void {
    const folder = this.hooks.folder()
    const files = folder ? this.store.filesIn(folder) : []
    this.rows = buildRows(files, this.filter)
    const counts = folder ? this.store.counts(folder) : { errors: 0, warnings: 0, infos: 0 }
    const parts = [counts.errors ? plural(counts.errors, 'error') : '', counts.warnings ? plural(counts.warnings, 'warning') : '', counts.infos ? plural(counts.infos, 'note') : ''].filter(Boolean)
    this.summary.textContent = parts.join(', ') || 'No problems'
    this.empty.hidden = this.rows.length > 0
    this.list.hidden = this.rows.length === 0
    this.spacer.style.height = `${this.rows.length * ROW_HEIGHT}px`
    const view = this.list.clientHeight || FALLBACK_HEIGHT
    const { start, end } = visibleWindow(this.rows.length, ROW_HEIGHT, this.list.scrollTop, view)
    const count = end - start
    while (this.pool.length < count) {
      const row = this.makeRow()
      this.pool.push(row)
      this.list.append(row)
    }
    for (let i = 0; i < this.pool.length; i++) {
      const el = this.pool[i] as HTMLElement
      const row = i < count ? this.rows[start + i] : undefined
      if (!row) { el.hidden = true; el.className = 'lsp-row'; delete el.dataset.path; continue }
      this.fill(el, row, start + i)
    }
  }

  private makeRow(): HTMLElement {
    return h('div', { class: 'lsp-problem lsp-row', role: 'listitem' },
      h('button', { class: 'lsp-problem-open', type: 'button' },
        h('span', { class: 'lsp-problem-label' }), h('span', { class: 'lsp-problem-where' }), h('span', { class: 'lsp-problem-message' }), h('span', { class: 'lsp-problem-source' })),
      h('span', { class: 'lsp-problems-path lsp-file-path' }), h('span', { class: 'lsp-problems-count lsp-file-count' }))
  }

  private fill(el: HTMLElement, row: ProblemRow, index: number): void {
    el.hidden = false
    el.style.transform = `translateY(${index * ROW_HEIGHT}px)`
    el.dataset.index = String(index)
    el.dataset.path = row.path
    const open = el.firstElementChild as HTMLElement
    const path = el.children[1] as HTMLElement
    const count = el.children[2] as HTMLElement
    const isFile = row.kind === 'file'
    open.hidden = isFile
    path.hidden = !isFile
    count.hidden = !isFile
    if (row.kind === 'file') {
      el.className = 'lsp-problems-file lsp-row'
      el.title = row.path
      path.textContent = row.path
      count.textContent = String(row.count)
      delete el.dataset.line
      return
    }
    el.className = `lsp-problem lsp-row lsp-row-problem sev-${row.severity}`
    el.dataset.severity = row.severity
    el.dataset.line = String(row.line)
    open.title = `Open ${row.path} at line ${row.line}`
    const [label, where, message, source] = Array.from(open.children) as HTMLElement[]
    label.replaceChildren(icon(SEVERITY_ICON[row.severity]), h('span', { class: 'lsp-problem-word' }, SEVERITY_WORD[row.severity]))
    where.textContent = `${baseName(row.path)}:${row.line}`
    message.textContent = row.message
    source.textContent = row.source
    source.hidden = !row.source
  }

  private onClick(event: Event): void {
    const el = (event.target as HTMLElement).closest<HTMLElement>('.lsp-row-problem')
    if (!el) return
    const row = this.rows[Number(el.dataset.index)]
    if (row?.kind === 'problem') this.hooks.open(row.path, row.line)
  }
}
