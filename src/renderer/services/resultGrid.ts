import type { DbCell } from '../../shared/dbConnections'
import { api } from '../api'
import { openContextMenu } from '../components/contextMenu'
import { h } from '../dom'
import { cellText, columnWidths, compareCells, ROW_HEIGHT, rowAsJson, visibleRange, type SortState } from './gridData'
import { openCellViewer } from './cellViewer'

const GUTTER = 52

export interface GridCell { row: number; column: number }

/**
 * A results grid with a fixed row height that only builds the rows on screen, so 1000 rows cost about 30 nodes.
 * Click a header to sort, drag its edge to resize, click a cell to pick it, Ctrl+C copies it and Enter or a double
 * click shows the whole value.
 */
export class ResultGrid {
  readonly el: HTMLElement
  private readonly header = h('div', { class: 'svc-grid-head', role: 'row' })
  private readonly layer = h('div', { class: 'svc-grid-rows', role: 'rowgroup' })
  private readonly scroller: HTMLElement
  private columns: string[] = []
  private rows: DbCell[][] = []
  private shown: DbCell[][] = []
  private widths: number[] = []
  private sort: SortState = null
  private needle = ''
  private cell: GridCell | null = null
  private frame = 0
  /** Called when the picked cell, the sort or the filter changes, so the owner can redraw its status line. */
  onChange: () => void = () => undefined

  constructor(label: string) {
    this.scroller = h('div', { class: 'svc-grid-scroll', tabindex: 0, role: 'table', 'aria-label': label }, this.header, this.layer)
    this.el = h('div', { class: 'svc-grid' }, this.scroller)
    this.scroller.addEventListener('scroll', () => {
      if (this.frame) return
      this.frame = requestAnimationFrame(() => { this.frame = 0; this.paint() })
    }, { passive: true })
    this.layer.addEventListener('click', (event) => { const at = this.cellAt(event); if (at) this.pick(at) })
    this.layer.addEventListener('dblclick', (event) => { const at = this.cellAt(event); if (at) { this.pick(at); this.view() } })
    this.layer.addEventListener('contextmenu', (event) => this.menu(event))
    this.scroller.addEventListener('keydown', (event) => this.key(event))
  }

  set(columns: string[], rows: DbCell[][]): void {
    this.columns = columns
    this.rows = rows
    this.widths = columnWidths(columns, rows)
    this.sort = null
    this.cell = null
    this.scroller.scrollTop = 0
    this.scroller.scrollLeft = 0
    this.paintHeader()
    this.apply()
  }

  filter(text: string): void {
    this.needle = text.trim().toLowerCase()
    this.cell = null
    this.apply()
  }

  get count(): number { return this.shown.length }
  get total(): number { return this.rows.length }
  get picked(): { column: string; value: DbCell } | null {
    if (!this.cell) return null
    return { column: this.columns[this.cell.column], value: this.shown[this.cell.row]?.[this.cell.column] ?? null }
  }
  /** The rows in their shown order, for Copy as CSV. */
  get visibleRows(): DbCell[][] { return this.shown }
  get columnNames(): string[] { return this.columns }

  private apply(): void {
    const filtered = this.needle ? this.rows.filter((row) => row.some((cell) => cellText(cell).toLowerCase().includes(this.needle))) : this.rows
    const sort = this.sort
    this.shown = sort ? [...filtered].sort((a, b) => compareCells(a[sort.column], b[sort.column]) * (sort.dir === 'asc' ? 1 : -1)) : filtered
    this.layer.style.height = `${this.shown.length * ROW_HEIGHT}px`
    this.paint()
    this.onChange()
  }

  private template(): string { return `${GUTTER}px ${this.widths.map((w) => `${w}px`).join(' ')}` }
  private width(): number { return GUTTER + this.widths.reduce((a, b) => a + b, 0) + 8 }

  private paintHeader(): void {
    const template = this.template()
    this.header.replaceChildren(h('span', { class: 'svc-grid-num', 'aria-hidden': 'true' }), ...this.columns.map((name, index) => {
      const dir = this.sort?.column === index ? this.sort.dir : null
      const handle = h('span', { class: 'svc-grid-resize', 'aria-hidden': 'true' })
      handle.addEventListener('pointerdown', (event) => this.resize(event, index))
      return h('span', { class: 'svc-grid-col', role: 'columnheader', 'aria-sort': dir === 'asc' ? 'ascending' : dir === 'desc' ? 'descending' : 'none' },
        h('button', { type: 'button', class: 'svc-grid-sort', title: `Sort by ${name}`, onClick: () => this.toggleSort(index) },
          h('span', { class: 'svc-grid-name' }, name), dir ? h('span', { class: 'svc-grid-arrow', 'aria-hidden': 'true' }, dir === 'asc' ? '↑' : '↓') : null),
        handle)
    }))
    this.header.style.cssText = `grid-template-columns:${template};min-width:${this.width()}px`
    this.layer.style.minWidth = `${this.width()}px`
  }

  private toggleSort(column: number): void {
    const dir = this.sort?.column !== column ? 'asc' : this.sort.dir === 'asc' ? 'desc' : null
    this.sort = dir ? { column, dir } : null
    this.cell = null
    this.paintHeader()
    this.apply()
  }

  private resize(event: PointerEvent, index: number): void {
    event.preventDefault()
    event.stopPropagation()
    const startX = event.clientX
    const start = this.widths[index]
    const move = (e: PointerEvent): void => {
      this.widths = this.widths.map((w, i) => (i === index ? Math.max(48, Math.min(1200, start + e.clientX - startX)) : w))
      this.paintHeader()
      this.paint()
    }
    const up = (): void => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up) }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
  }

  private paint(): void {
    const { start, end } = visibleRange(this.scroller.scrollTop, this.scroller.clientHeight || 400, this.shown.length)
    const style = `grid-template-columns:${this.template()};min-width:${this.width()}px`
    const nodes: HTMLElement[] = []
    for (let index = start; index < end; index++) {
      const row = this.shown[index]
      const picked = this.cell?.row === index ? this.cell.column : -1
      nodes.push(h('div', { class: picked >= 0 ? 'svc-grid-row picked' : 'svc-grid-row', role: 'row', 'data-row': String(index), style: `top:${index * ROW_HEIGHT}px;${style}` },
        h('span', { class: 'svc-grid-num' }, String(index + 1)),
        ...row.map((cell, column) => h('span', {
          class: [cell === null ? 'null' : typeof cell === 'number' ? 'num' : '', column === picked ? 'cell-picked' : ''].join(' ').trim(),
          'data-col': String(column), title: cell === null ? 'NULL' : cellText(cell).slice(0, 300)
        }, cell === null ? 'NULL' : cellText(cell)))))
    }
    this.layer.replaceChildren(...nodes)
  }

  private cellAt(event: Event): GridCell | null {
    const span = (event.target as HTMLElement).closest<HTMLElement>('[data-col]')
    const row = span?.parentElement?.dataset.row
    return span && row !== undefined ? { row: Number(row), column: Number(span.dataset.col) } : null
  }

  private pick(cell: GridCell): void {
    this.cell = cell
    this.paint()
    this.reveal()
    this.scroller.focus({ preventScroll: true })
    this.onChange()
  }

  private reveal(): void {
    if (!this.cell) return
    const top = this.cell.row * ROW_HEIGHT
    const head = this.header.offsetHeight
    if (top < this.scroller.scrollTop) this.scroller.scrollTop = top
    else if (top + ROW_HEIGHT > this.scroller.scrollTop + this.scroller.clientHeight - head) this.scroller.scrollTop = top + ROW_HEIGHT - this.scroller.clientHeight + head
  }

  private key(event: KeyboardEvent): void {
    if (!this.shown.length) return
    const cell = this.cell ?? { row: 0, column: 0 }
    const moves: Record<string, GridCell> = {
      ArrowDown: { row: Math.min(this.shown.length - 1, cell.row + 1), column: cell.column },
      ArrowUp: { row: Math.max(0, cell.row - 1), column: cell.column },
      ArrowRight: { row: cell.row, column: Math.min(this.columns.length - 1, cell.column + 1) },
      ArrowLeft: { row: cell.row, column: Math.max(0, cell.column - 1) }
    }
    const next = moves[event.key]
    if (next) { event.preventDefault(); this.pick(this.cell ? next : cell); return }
    if (!this.cell) return
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'c') { event.preventDefault(); void this.copy(cellText(this.picked?.value ?? null)) }
    else if (event.key === 'Enter') { event.preventDefault(); this.view() }
  }

  private view(): void {
    const picked = this.picked
    const anchor = this.layer.querySelector('.cell-picked')
    if (picked && anchor) openCellViewer(anchor, picked.column, picked.value, () => this.scroller.focus({ preventScroll: true }))
  }

  private menu(event: MouseEvent): void {
    const at = this.cellAt(event)
    if (!at) return
    event.preventDefault()
    this.pick(at)
    const row = this.shown[at.row]
    openContextMenu({
      x: event.clientX, y: event.clientY, label: 'Cell', returnFocus: this.scroller,
      entries: [
        { label: 'Copy value', keys: 'Ctrl+C', run: () => void this.copy(cellText(row[at.column])) },
        { label: 'Copy row', detail: 'Tab separated', run: () => void this.copy(row.map(cellText).join('\t')) },
        { label: 'Copy row as JSON', run: () => void this.copy(rowAsJson(this.columns, row)) },
        { label: 'Copy column name', run: () => void this.copy(this.columns[at.column]) },
        'separator',
        { label: 'View value', keys: 'Enter', run: () => this.view() }
      ]
    })
  }

  private async copy(text: string): Promise<void> {
    await api.writeClipboard(text).catch(() => undefined)
  }

  destroy(): void { cancelAnimationFrame(this.frame) }
}
