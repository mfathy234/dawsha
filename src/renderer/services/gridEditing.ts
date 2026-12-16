import type { DbCell } from '../../shared/dbConnections'
import { h } from '../dom'

export type Row = DbCell[]

export const TRASH = '<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5"/></svg>'

/** What a grid asks of whoever owns its pending edits. The grid draws and routes keys; the owner decides what is allowed and what changes. */
export interface GridEditing {
  headerMark(column: number): { key: boolean; type: string }
  display(row: Row, column: number): { text: string; tone: 'value' | 'null' | 'default'; numeric: boolean }
  cellClass(row: Row, column: number): string
  rowClass(row: Row): string
  isNew(row: Row): boolean
  isGone(row: Row): boolean
  /** Why this cell cannot be edited, or null. */
  blocked(row: Row, column: number): string | null
  editText(row: Row, column: number): string
  hint(column: number): string
  nullable(column: number): boolean
  /** Returns the error to show under the input, or null when the text was accepted. */
  commit(row: Row, column: number, text: string): string | null
  setNull(row: Row, column: number): void
  askDelete(row: Row): void
  undoDelete(row: Row): void
  label(row: Row): string
  save(): void
  explain(message: string): void
}

export interface CellEditOptions {
  left: number
  top: number
  width: number
  height: number
  text: string
  numeric: boolean
  /** True when the tip would run past the visible edge, so it hangs from the cell's far side instead. */
  alignEnd: boolean
  hint: string
  nullable: boolean
  /** Returns the error to show, or null when the edit was accepted. */
  commit(text: string): string | null
  cancel(): void
  tab(backwards: boolean): void
  setNull(): void
  save(): void
}

/** The box that sits over one cell while it is edited, with its hint or error underneath. It survives the grid redrawing its rows. */
export class CellEditor {
  readonly el = h('div', { class: 'svc-grid-edit' })
  private input = h('input', { class: 'cell-in', type: 'text', autocomplete: 'off', spellcheck: false })
  private tip = h('div', { class: 'tip', role: 'note' })
  private options: CellEditOptions | null = null

  constructor() {
    this.input.spellcheck = false
    this.el.append(this.input, this.tip)
    this.input.addEventListener('keydown', (event) => this.key(event))
    this.input.addEventListener('input', () => { if (this.tip.classList.contains('err')) this.show(this.options?.hint ?? '', false) })
    this.el.hidden = true
  }

  get open(): boolean { return this.options !== null }
  get text(): string { return this.input.value }
  contains(node: Node | null): boolean { return !!node && this.el.contains(node) }

  start(options: CellEditOptions, label: string): void {
    this.options = options
    Object.assign(this.el.style, { left: `${options.left}px`, top: `${options.top}px`, width: `${options.width}px`, height: `${options.height}px` })
    this.el.classList.toggle('flip', options.top > 150)
    this.el.classList.toggle('end', options.alignEnd)
    this.input.setAttribute('aria-label', `Edit ${label}`)
    this.input.classList.toggle('num', options.numeric)
    this.input.value = options.text
    this.show(options.hint, false)
    this.el.hidden = false
    this.refocus()
  }

  refocus(): void {
    this.input.focus({ preventScroll: true })
    this.input.setSelectionRange(this.input.value.length, this.input.value.length)
  }

  close(): void {
    this.options = null
    this.el.hidden = true
  }

  show(message: string, error: boolean): void {
    this.tip.classList.toggle('err', error)
    this.tip.setAttribute('role', error ? 'alert' : 'note')
    this.input.classList.toggle('bad', error)
    const nullHint = !error && this.options?.nullable ? ', Ctrl+0 sets NULL' : ''
    this.tip.replaceChildren(error ? message : `Enter keeps it, Esc cancels${nullHint}`, ...(error ? [] : [h('small', {}, message)]))
  }

  commit(): boolean {
    const options = this.options
    if (!options) return true
    const error = options.commit(this.input.value)
    if (error) { this.show(error, true); this.refocus(); return false }
    return true
  }

  private key(event: KeyboardEvent): void {
    const options = this.options
    if (!options) return
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') { event.preventDefault(); event.stopPropagation(); if (this.commit()) options.save(); return }
    if (event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); this.commit() }
    else if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); options.cancel() }
    else if (event.key === 'Tab') { event.preventDefault(); event.stopPropagation(); if (this.commit()) options.tab(event.shiftKey) }
    else if (event.ctrlKey && event.key === '0' && options.nullable) { event.preventDefault(); event.stopPropagation(); options.setNull() }
  }
}
