import type { DbCell } from '../../shared/dbConnections'
import { h } from '../dom'

export const ROW_HEIGHT = 30
const OVERSCAN = 6
const SAMPLE_ROWS = 100
const MIN_COLUMN = 80
const MAX_COLUMN = 320
const CHAR = 8

/** Column widths from the header and the first 100 rows, so a later row never reflows the grid. */
export function columnWidths(columns: readonly string[], rows: readonly DbCell[][]): number[] {
  return columns.map((name, index) => {
    let longest = name.length
    for (const row of rows.slice(0, SAMPLE_ROWS)) longest = Math.max(longest, String(row[index] ?? 'NULL').length)
    return Math.max(MIN_COLUMN, Math.min(MAX_COLUMN, longest * CHAR + 28))
  })
}

/** The rows that need nodes for a scroll position: the visible window plus a few either side. */
export function visibleRange(scrollTop: number, viewport: number, total: number): { start: number; end: number } {
  const start = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN)
  const end = Math.min(total, Math.ceil((scrollTop + viewport) / ROW_HEIGHT) + OVERSCAN)
  return { start, end }
}

/** A results grid with a fixed row height that only builds the rows on screen, so 1000 rows cost about 30 nodes. */
export class ResultGrid {
  readonly el: HTMLElement
  private readonly header = h('div', { class: 'svc-grid-head', role: 'row' })
  private readonly layer = h('div', { class: 'svc-grid-rows', role: 'rowgroup' })
  private readonly scroller: HTMLElement
  private columns: string[] = []
  private rows: DbCell[][] = []
  private shown: DbCell[][] = []
  private template = ''
  private width = 0
  private frame = 0

  constructor(label: string) {
    this.scroller = h('div', { class: 'svc-grid-scroll', tabindex: 0, role: 'table', 'aria-label': label },
      this.header, this.layer)
    this.el = h('div', { class: 'svc-grid' }, this.scroller)
    this.scroller.addEventListener('scroll', () => {
      if (this.frame) return
      this.frame = requestAnimationFrame(() => { this.frame = 0; this.paint() })
    }, { passive: true })
  }

  set(columns: string[], rows: DbCell[][]): void {
    this.columns = columns
    this.rows = rows
    const widths = columnWidths(columns, rows)
    this.template = widths.map((w) => `${w}px`).join(' ')
    this.width = widths.reduce((a, b) => a + b, 0) + 56
    this.header.replaceChildren(h('span', { class: 'svc-grid-n' }, '#'), ...columns.map((name) => h('span', { title: name }, name)))
    this.header.style.cssText = `grid-template-columns:48px ${this.template};min-width:${this.width}px`
    this.layer.style.minWidth = `${this.width}px`
    this.scroller.scrollTop = 0
    this.filter('')
  }

  filter(text: string): void {
    const needle = text.trim().toLowerCase()
    this.shown = needle ? this.rows.filter((row) => row.some((cell) => String(cell ?? '').toLowerCase().includes(needle))) : this.rows
    this.layer.style.height = `${this.shown.length * ROW_HEIGHT}px`
    this.paint()
  }

  get count(): number { return this.shown.length }

  private paint(): void {
    const { start, end } = visibleRange(this.scroller.scrollTop, this.scroller.clientHeight || 400, this.shown.length)
    const nodes: HTMLElement[] = []
    for (let index = start; index < end; index++) {
      const row = this.shown[index]
      nodes.push(h('div', { class: 'svc-grid-row', role: 'row', style: `top:${index * ROW_HEIGHT}px;grid-template-columns:48px ${this.template};min-width:${this.width}px` },
        h('span', { class: 'svc-grid-n' }, String(index + 1)),
        ...row.map((cell) => h('span', { class: cell === null ? 'null' : typeof cell === 'number' ? 'num' : '', title: cell === null ? 'NULL' : String(cell).slice(0, 300) }, cell === null ? 'NULL' : String(cell)))))
    }
    this.layer.replaceChildren(...nodes)
  }

  destroy(): void { cancelAnimationFrame(this.frame) }
}
