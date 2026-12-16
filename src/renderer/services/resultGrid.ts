import type { DbCell } from '../../shared/dbConnections'
import { api } from '../api'
import { openContextMenu } from '../components/contextMenu'
import { h, icon } from '../dom'
import { cellText, columnWidths, compareCells, ROW_HEIGHT, rowAsJson, visibleRange, type SortState } from './gridData'
import { openCellViewer } from './cellViewer'
import { CellEditor, TRASH, type GridEditing, type Row } from './gridEditing'

const GUTTER = 52
const ACTION = 64
const TIP_WIDTH = 300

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
  private editing: GridEditing | null = null
  private readonly editor = new CellEditor()
  private editAt: GridCell | null = null
  /** Called when the picked cell, the sort or the filter changes, so the owner can redraw its status line. */
  onChange: () => void = () => undefined

  constructor(label: string) {
    this.scroller = h('div', { class: 'svc-grid-scroll', tabindex: 0, role: 'table', 'aria-label': label }, this.header, this.layer)
    this.el = h('div', { class: 'svc-grid' }, this.scroller)
    this.scroller.addEventListener('scroll', () => {
      if (this.frame) return
      this.frame = requestAnimationFrame(() => { this.frame = 0; this.paint() })
    }, { passive: true })
    this.layer.addEventListener('click', (event) => this.click(event))
    this.layer.addEventListener('dblclick', (event) => { const at = this.cellAt(event); if (at) { this.pick(at); this.open() } })
    this.layer.addEventListener('contextmenu', (event) => this.menu(event))
    this.scroller.addEventListener('keydown', (event) => this.key(event))
  }

  set(columns: string[], rows: DbCell[][]): void {
    this.columns = columns
    this.rows = rows
    this.widths = columnWidths(columns, rows)
    this.sort = null
    this.cell = null
    this.closeEdit()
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

  /** Turns on editing: cells become editable where the owner allows, rows can be added and deleted. Pass null to go back to read only. */
  setEditing(editing: GridEditing | null): void {
    this.closeEdit()
    this.editing = editing
    if (editing) this.widths = this.widths.map((w, i) => { const mark = editing.headerMark(i); return Math.max(w, (this.columns[i]?.length ?? 0) * 8 + mark.type.length * 7 + (mark.key ? 34 : 0) + 44) })
    this.paintHeader()
    this.apply()
  }

  /** Draws the rows again after the owner's pending edits changed. */
  repaint(): void { this.apply() }

  addRow(row: Row): void {
    this.rows.push(row)
    this.sort = null
    this.paintHeader()
    this.apply()
    this.scroller.scrollTop = this.layer.offsetHeight
  }

  removeRow(row: Row): void {
    this.rows = this.rows.filter((r) => r !== row)
    this.closeEdit()
    this.apply()
  }

  /** Starts editing a cell of this row, whichever place the sort put it in. Returns false when nothing could be edited. */
  editRow(row: Row, column: number): boolean {
    const index = this.shown.indexOf(row)
    if (index < 0) return false
    this.pick({ row: index, column }, false)
    return this.beginEdit()
  }

  focus(): void { this.scroller.focus({ preventScroll: true }) }

  /** Ends an open edit as Enter would. False when the text was refused, so the caller must not go on. */
  finishEdit(): boolean { return !this.editAt || this.editor.commit() }

  get isEditing(): boolean { return this.editAt !== null }

  get count(): number { return this.shown.length }
  get total(): number { return this.rows.length }
  get picked(): { column: string; value: DbCell } | null {
    if (!this.cell) return null
    const row = this.shown[this.cell.row]
    if (this.editing && row) {
      const shown = this.editing.display(row, this.cell.column)
      return { column: this.columns[this.cell.column], value: shown.tone === 'value' ? shown.text : null }
    }
    return { column: this.columns[this.cell.column], value: row?.[this.cell.column] ?? null }
  }
  /** The rows in their shown order, for Copy as CSV. */
  get visibleRows(): DbCell[][] { return this.shown }
  get columnNames(): string[] { return this.columns }

  private apply(): void {
    const editing = this.editing
    const added = editing ? this.rows.filter((row) => editing.isNew(row)) : []
    const base = editing ? this.rows.filter((row) => !editing.isNew(row)) : this.rows
    const filtered = this.needle ? base.filter((row) => row.some((cell) => cellText(cell).toLowerCase().includes(this.needle))) : base
    const sort = this.sort
    const ordered = sort ? [...filtered].sort((a, b) => compareCells(a[sort.column], b[sort.column]) * (sort.dir === 'asc' ? 1 : -1)) : filtered
    this.shown = added.length ? [...ordered, ...added] : ordered
    this.layer.style.height = `${this.shown.length * ROW_HEIGHT}px`
    this.paint()
    this.onChange()
  }

  private template(): string { return `${GUTTER}px ${this.widths.map((w) => `${w}px`).join(' ')}${this.editing ? ` ${ACTION}px` : ''}` }
  private width(): number { return GUTTER + this.widths.reduce((a, b) => a + b, 0) + (this.editing ? ACTION : 0) + 8 }

  private paintHeader(): void {
    const template = this.template()
    const editing = this.editing
    this.header.replaceChildren(h('span', { class: 'svc-grid-num', 'aria-hidden': 'true' }), ...this.columns.map((name, index) => {
      const mark = editing?.headerMark(index)
      const dir = this.sort?.column === index ? this.sort.dir : null
      const handle = h('span', { class: 'svc-grid-resize', 'aria-hidden': 'true' })
      handle.addEventListener('pointerdown', (event) => this.resize(event, index))
      return h('span', { class: 'svc-grid-col', role: 'columnheader', 'aria-sort': dir === 'asc' ? 'ascending' : dir === 'desc' ? 'descending' : 'none' },
        h('button', { type: 'button', class: 'svc-grid-sort', title: `Sort by ${name}`, onClick: () => this.toggleSort(index) },
          mark?.key ? h('span', { class: 'svc-grid-key' }, 'key') : null, h('span', { class: 'svc-grid-name' }, name), mark?.type ? h('small', { class: 'svc-grid-type' }, mark.type) : null, dir ? h('span', { class: 'svc-grid-arrow', 'aria-hidden': 'true' }, dir === 'asc' ? '↑' : '↓') : null),
        handle)
    }), ...(editing ? [h('span', { class: 'svc-grid-act-head', 'aria-hidden': 'true' })] : []))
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
      const rowClass = ['svc-grid-row', picked >= 0 ? 'picked' : '', this.editing?.rowClass(row) ?? ''].filter(Boolean).join(' ')
      nodes.push(h('div', { class: rowClass, role: 'row', 'data-row': String(index), style: `top:${index * ROW_HEIGHT}px;${style}` },
        h('span', { class: 'svc-grid-num' }, this.editing?.isNew(row) ? 'new' : String(index + 1)),
        ...row.map((_, column) => this.cellNode(row, column, picked)), ...(this.editing ? [this.actionNode(row)] : [])))
    }
    this.layer.replaceChildren(...nodes, this.editor.el)
    if (this.editAt) this.editor.refocus()
  }

  private cellNode(row: Row, column: number, picked: number): HTMLElement {
    const shown = this.editing ? this.editing.display(row, column) : { text: row[column] === null ? 'NULL' : cellText(row[column]), tone: row[column] === null ? 'null' as const : 'value' as const, numeric: typeof row[column] === 'number' }
    const classes = [shown.tone === 'null' ? 'null' : shown.tone === 'default' ? 'dflt' : shown.numeric ? 'num' : '', column === picked ? 'cell-picked' : '', this.editing?.cellClass(row, column) ?? ''].filter(Boolean).join(' ')
    return h('span', { class: classes, 'data-col': String(column), title: shown.text.slice(0, 300) }, shown.text)
  }

  private actionNode(row: Row): HTMLElement {
    const gone = this.editing!.isGone(row)
    const name = this.editing!.label(row)
    const button = gone
      ? h('button', { type: 'button', class: 'svc-grid-rowbtn keep', 'data-act': 'undo', 'aria-label': `Undo the delete of ${name}` }, 'Undo')
      : h('button', { type: 'button', class: 'svc-grid-rowbtn del', 'data-act': 'del', 'aria-label': `Delete ${name}`, title: `Delete ${name}` }, icon(TRASH))
    return h('span', { class: 'svc-grid-act' }, button)
  }

  private click(event: MouseEvent): void {
    const act = (event.target as HTMLElement).closest<HTMLElement>('[data-act]')
    const rowAt = act?.closest<HTMLElement>('[data-row]')?.dataset.row
    if (act && rowAt !== undefined && this.editing) {
      const row = this.shown[Number(rowAt)]
      if (act.dataset.act === 'del') this.editing.askDelete(row); else this.editing.undoDelete(row)
      return
    }
    const at = this.cellAt(event)
    if (!at) return
    if (this.editAt && (this.editAt.row !== at.row || this.editAt.column !== at.column) && !this.editor.commit()) return
    this.pick(at)
  }

  private cellAt(event: Event): GridCell | null {
    const span = (event.target as HTMLElement).closest<HTMLElement>('[data-col]')
    const row = span?.parentElement?.dataset.row
    return span && row !== undefined ? { row: Number(row), column: Number(span.dataset.col) } : null
  }

  /** Moves the pick by changing classes in place: replacing the clicked node between the two clicks of a double click would swallow the double click. */
  private markPicked(): void {
    this.layer.querySelectorAll('.cell-picked').forEach((node) => node.classList.remove('cell-picked'))
    this.layer.querySelectorAll('.svc-grid-row.picked').forEach((node) => node.classList.remove('picked'))
    if (!this.cell) return
    const row = this.layer.querySelector(`[data-row="${this.cell.row}"]`)
    row?.classList.add('picked')
    row?.querySelector(`[data-col="${this.cell.column}"]`)?.classList.add('cell-picked')
  }

  private pick(cell: GridCell, focus = true): void {
    this.cell = cell
    this.markPicked()
    this.reveal()
    if (focus && !this.editAt) this.scroller.focus({ preventScroll: true })
    this.onChange()
  }

  /** A double click or Enter edits the cell when it can be edited, and shows its whole value when it cannot. */
  private open(): void {
    if (this.editing && this.cell) {
      const reason = this.editing.blocked(this.shown[this.cell.row], this.cell.column)
      if (!reason) { this.beginEdit(); return }
      this.editing.explain(reason)
      return
    }
    this.view()
  }

  private beginEdit(): boolean {
    const editing = this.editing
    const at = this.cell
    if (!editing || !at) return false
    const row = this.shown[at.row]
    if (editing.blocked(row, at.column)) return false
    this.editAt = at
    this.reveal()
    this.paint()
    const left = GUTTER + this.widths.slice(0, at.column).reduce((a, b) => a + b, 0)
    this.editor.start({
      left, top: at.row * ROW_HEIGHT, width: this.widths[at.column], height: ROW_HEIGHT, alignEnd: left + TIP_WIDTH > this.scroller.scrollLeft + this.scroller.clientWidth, text: editing.editText(row, at.column), numeric: typeof row[at.column] === 'number',
      hint: editing.hint(at.column), nullable: editing.nullable(at.column),
      commit: (text) => { const error = editing.commit(row, at.column, text); if (!error) this.closeEdit(true); return error },
      cancel: () => this.closeEdit(true), tab: (backwards) => this.tab(backwards), save: () => editing.save(),
      setNull: () => { editing.setNull(row, at.column); this.closeEdit(true) }
    }, this.columns[at.column])
    return true
  }

  private closeEdit(refocus = false): void {
    if (!this.editAt) return
    this.editAt = null
    this.editor.close()
    this.paint()
    if (refocus) this.scroller.focus({ preventScroll: true })
    this.onChange()
  }

  /** Tab goes to the next editable cell of the row, then on to the next row; Shift+Tab goes back. */
  private tab(backwards: boolean): void {
    const editing = this.editing
    const from = this.cell
    if (!editing || !from) return
    const step = backwards ? -1 : 1
    let { row, column } = from
    for (let guard = 0; guard < this.columns.length * Math.max(1, this.shown.length); guard++) {
      column += step
      if (column >= this.columns.length) { column = 0; row++ }
      if (column < 0) { column = this.columns.length - 1; row-- }
      if (row < 0 || row >= this.shown.length) return
      if (!editing.blocked(this.shown[row], column)) { this.pick({ row, column }, false); this.beginEdit(); return }
    }
  }

  private reveal(): void {
    if (!this.cell) return
    const top = this.cell.row * ROW_HEIGHT
    const head = this.header.offsetHeight
    if (top < this.scroller.scrollTop) this.scroller.scrollTop = top
    else if (top + ROW_HEIGHT > this.scroller.scrollTop + this.scroller.clientHeight - head) this.scroller.scrollTop = top + ROW_HEIGHT - this.scroller.clientHeight + head
  }

  private key(event: KeyboardEvent): void {
    if (!this.shown.length || this.editAt) return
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
    else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's' && this.editing) { event.preventDefault(); this.editing.save() }
    else if (event.key === 'Enter' && event.shiftKey) { event.preventDefault(); this.view() }
    else if (event.key === 'Enter' || event.key === 'F2') { event.preventDefault(); this.open() }
    else if (event.key === 'Delete' && this.editing) { event.preventDefault(); this.clear() }
  }

  private clear(): void {
    const at = this.cell
    if (!this.editing || !at) return
    const row = this.shown[at.row]
    const reason = this.editing.blocked(row, at.column)
    if (reason) this.editing.explain(reason)
    else if (!this.editing.nullable(at.column)) this.editing.explain(`${this.columns[at.column]} cannot be NULL. The column is NOT NULL.`)
    else this.editing.setNull(row, at.column)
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
        ...this.editEntries(row, at),
        { label: 'View value', keys: this.editing ? 'Shift+Enter' : 'Enter', run: () => this.view() }
      ]
    })
  }

  private editEntries(row: Row, at: GridCell): Exclude<Parameters<typeof openContextMenu>[0]['entries'][number], never>[] {
    const editing = this.editing
    if (!editing) return []
    const canEdit = !editing.blocked(row, at.column)
    return [
      { label: 'Edit cell', keys: 'F2', run: () => (canEdit ? void this.beginEdit() : editing.explain(editing.blocked(row, at.column) ?? '')) },
      { label: 'Set NULL', keys: 'Delete', run: () => this.clear() },
      { label: editing.isGone(row) ? 'Undo delete' : `Delete ${editing.label(row)}`, run: () => (editing.isGone(row) ? editing.undoDelete(row) : editing.askDelete(row)) },
      'separator'
    ]
  }

  private async copy(text: string): Promise<void> {
    await api.writeClipboard(text).catch(() => undefined)
  }

  destroy(): void { cancelAnimationFrame(this.frame) }
}
