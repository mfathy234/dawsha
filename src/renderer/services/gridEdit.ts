import type { DbCell, DbConnectionInfo, DbOrigin } from '../../shared/dbConnections'
import { api } from '../api'
import { confirmDialog } from '../components/dialogs'
import { h } from '../dom'
import { cellText } from './gridData'
import { panelNodes } from './gridEditPanel'
import type { GridEditing, Row } from './gridEditing'
import { EditModel, planEditing, toEngine } from './editModel'
import type { ResultGrid } from './resultGrid'

export interface EditSource { columns: string[]; rows: DbCell[][]; origin?: DbOrigin; database?: string }

let showSql = true
const NOTE_MS = 3200
const TOAST_MS = 2800
const SAVING_NOTE = 'Saving. Edits can start again when the save finishes.'
const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`

/**
 * Edit in place for one grid. It decides from the server's catalog whether the rows can be changed, holds the pending
 * edits, shows what will run, and saves them in one transaction. The grid only draws and routes keys.
 */
export class GridEditor implements GridEditing {
  /** The reason editing is off, when there is one worth saying. */
  readonly notice = h('div', { class: 'db-edit-notice', role: 'note', hidden: true })
  /** The pending-changes bar, the SQL preview and the save error; sits under the grid. */
  readonly panel = h('div', { class: 'db-edit-panel', hidden: true })
  readonly addButton = h('button', { type: 'button', class: 'btn small', title: 'Add a row to this table', hidden: true }, 'Add row')
  private model: EditModel | null = null
  private target: { schema: string; table: string; database?: string } | null = null
  private ticket = 0
  private saving = false
  private error: string | null = null
  private toast: string | null = null
  private note: string | null = null
  private timers: number[] = []

  constructor(private readonly grid: ResultGrid, private readonly connection: DbConnectionInfo, private readonly touched: () => void, private readonly reload: () => void) {
    this.addButton.addEventListener('click', () => this.addRow())
  }

  get dirty(): boolean { return !!this.model?.dirty }
  get pending(): number { return this.model?.count ?? 0 }

  /** Drops the pending state and goes read only until the next attach. */
  reset(): void {
    this.ticket++
    this.model = null
    this.target = null
    this.saving = false
    this.error = null
    this.grid.setEditing(null)
    this.addButton.hidden = true
    this.panel.hidden = true
    this.notice.hidden = true
  }

  dispose(): void { this.ticket++; this.timers.forEach((t) => window.clearTimeout(t)) }

  /** Works out whether the rows can be edited. Resolves to the line the status bar adds, or an empty string when editing is off or the answer is stale. */
  async attach(source: EditSource): Promise<string> {
    this.reset()
    const ticket = this.ticket
    if (!source.columns.length || this.connection.engine === 'mongodb' || this.connection.readOnly) return ''
    const origin = source.origin
    let info = null
    if (origin) {
      const out = await api.db.editInfo(this.connection.id, origin.schema, origin.table, source.database).catch(() => null)
      if (ticket !== this.ticket) return ''
      info = out && out.ok ? out.info : null
    }
    const plan = planEditing(this.connection, source.columns, origin, info)
    if (!plan.editable) { this.notice.replaceChildren(h('b', {}, 'Editing is off. '), plan.reason); this.notice.hidden = false; return '' }
    this.target = { schema: origin!.schema, table: origin!.table, database: source.database }
    this.model = new EditModel(plan, toEngine(this.connection), origin!.table, source.columns.length)
    this.grid.setEditing(this)
    this.addButton.hidden = false
    this.paint()
    return `Editing on, ${plan.info.key.join(', ')} identifies each row`
  }

  private get tableName(): string {
    const t = this.target
    return !t ? '' : this.connection.engine === 'sqlite' ? t.table : `${t.schema}.${t.table}`
  }

  private get m(): EditModel { return this.model! }

  headerMark(column: number): { key: boolean; type: string } { return { key: this.m.isKey(column), type: this.m.typeOf(column).toLowerCase() } }

  display(row: Row, column: number): { text: string; tone: 'value' | 'null' | 'default'; numeric: boolean } {
    const hold = this.m.placeholder(row, column)
    if (hold) return { text: hold === 'auto' ? '(auto)' : 'default', tone: 'default', numeric: false }
    const value = this.m.value(row, column)
    if (value === null || value === undefined) return { text: 'NULL', tone: 'null', numeric: false }
    return { text: cellText(value), tone: 'value', numeric: typeof value === 'number' || ['int', 'decimal', 'float'].includes(this.m.columnInfo(column)?.kind ?? '') }
  }

  cellClass(row: Row, column: number): string {
    const parts = [this.m.isChanged(row, column) ? 'chg' : '', this.m.isFailed(row, column) ? 'bad' : '', !this.m.isNew(row) && this.m.blocked(row, column) ? 'ro' : '']
    return parts.filter(Boolean).join(' ')
  }

  rowClass(row: Row): string { return this.m.isNew(row) ? 'newrow' : this.m.isGone(row) ? 'gone' : '' }
  isNew(row: Row): boolean { return !!this.model?.isNew(row) }
  isGone(row: Row): boolean { return !!this.model?.isGone(row) }
  blocked(row: Row, column: number): string | null { return this.saving ? SAVING_NOTE : this.m.blocked(row, column) }
  editText(row: Row, column: number): string { return this.m.editText(row, column) }
  hint(column: number): string { return this.m.hint(column) }
  nullable(column: number): boolean { return !!this.m.columnInfo(column)?.nullable }
  label(row: Row): string { return this.m.label(row) }

  commit(row: Row, column: number, text: string): string | null {
    if (this.saving) return SAVING_NOTE
    const error = this.m.commit(row, column, text)
    if (!error) this.changed()
    return error
  }

  setNull(row: Row, column: number): void {
    if (this.saving) { this.explain(SAVING_NOTE); return }
    const error = this.m.setNull(row, column)
    if (error) this.explain(error); else this.changed()
  }

  explain(message: string): void {
    this.note = message
    this.paint()
    this.timers.push(window.setTimeout(() => { if (this.note === message) { this.note = null; this.paint() } }, NOTE_MS))
  }

  private changed(): void {
    this.error = null
    this.m.clearFailures()
    this.touched()
    this.grid.repaint()
    this.paint()
  }

  addRow(): void {
    if (!this.model) return
    if (this.saving) { this.explain(SAVING_NOTE); return }
    if (!this.grid.finishEdit()) return
    const row = this.m.addRow()
    this.grid.addRow(row)
    const column = row.findIndex((_, i) => !this.m.blocked(row, i) && !this.m.columnInfo(i)?.auto)
    this.touched()
    this.paint()
    if (column >= 0) this.grid.editRow(row, column)
  }

  async askDelete(row: Row): Promise<void> {
    if (!this.model || this.saving) return
    const name = this.m.label(row)
    const fresh = this.m.isNew(row)
    const ok = await confirmDialog({
      title: `Delete ${name}?`,
      body: fresh ? 'This new row has not been saved yet, so it is simply removed.'
        : `${name} (${this.m.keyText(row)}) will be removed from ${this.tableName} when you save. Until then you can undo it.`,
      confirmLabel: `Delete ${name}`
    })
    this.grid.focus()
    if (!ok || !this.model) return
    if (fresh) { this.m.removeNew(row); this.grid.removeRow(row) } else this.m.markDelete(row)
    this.changed()
  }

  undoDelete(row: Row): void {
    if (this.saving) { this.explain(SAVING_NOTE); return }
    this.m.undoDelete(row)
    this.changed()
  }

  async discard(): Promise<void> {
    if (!this.model || this.saving || !this.model.dirty) return
    const n = this.m.count
    const ok = await confirmDialog({
      title: `Discard ${plural(n, 'pending change')}?`,
      body: `The ${this.m.summary()} you have not saved will be lost. ${this.tableName} is not changed.`,
      confirmLabel: `Discard ${plural(n, 'change')}`
    })
    this.grid.focus()
    if (!ok || !this.model) return
    for (const row of this.m.discard()) this.grid.removeRow(row)
    this.changed()
  }

  /** Asks before something replaces the rows while edits are pending. */
  async confirmLeave(action: string): Promise<boolean> {
    if (!this.model?.dirty) return true
    const n = this.m.count
    return confirmDialog({
      title: `${action} and discard ${plural(n, 'pending change')}?`,
      body: `The ${this.m.summary()} you have not saved will be lost.`,
      confirmLabel: `Discard ${plural(n, 'change')}`
    })
  }

  save(): void { void this.persist() }

  private async persist(): Promise<void> {
    const model = this.model
    const target = this.target
    if (!model || !target || this.saving || !model.dirty || !this.grid.finishEdit()) return
    const problem = model.problem()
    if (problem) { this.error = problem; this.grid.repaint(); this.paint(); return }
    const ticket = this.ticket
    const pairs = model.pairs()
    this.error = null
    this.note = null
    this.saving = true
    this.paint()
    const out = await api.db.apply(this.connection.id, target.schema, target.table, pairs.map((p) => p.change), target.database)
      .catch(() => ({ ok: false as const, error: 'Dawsha could not reach the database service. Try again.' }))
    if (ticket !== this.ticket) return
    this.saving = false
    if (!out.ok) {
      this.error = out.error
      if ('failedIndex' in out && out.failedIndex !== undefined) model.failRow(out.failedIndex)
      this.grid.repaint()
      this.paint()
      return
    }
    this.toast = `Saved ${plural(pairs.length, 'change')} to ${this.tableName}`
    this.timers.push(window.setTimeout(() => { this.toast = null; this.paint() }, TOAST_MS))
    this.reset()
    this.reload()
  }

  private paint(): void {
    if (!this.model) { this.panel.hidden = true; return }
    const model = this.model
    this.panel.hidden = false
    this.panel.replaceChildren(...panelNodes({
      table: this.tableName, count: model.count, summary: model.summary(), saving: this.saving, error: this.error, toast: this.toast, note: this.note, showSql,
      statements: model.previews()
    }, {
      toggleSql: (on) => { showSql = on; this.paint() }, discard: () => void this.discard(), save: () => this.save()
    }))
  }

}
