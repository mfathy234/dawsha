import { BROWSE_ROWS, formatDuration, type DbColumn, type DbConnectionInfo } from '../../shared/dbConnections'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { exportButton, gridStatus, type DbDoc } from './dbDoc'
import { dbState } from './dbState'
import { GridEditor } from './gridEdit'
import { ResultGrid } from './resultGrid'

type Mode = 'data' | 'columns'

/** A table tab: its first rows in a sortable grid, or its columns. */
export class TableDoc implements DbDoc {
  readonly kind = 'table'
  readonly key: string
  readonly el = h('section', { class: 'db-doc' })
  keep = false
  title: string
  private readonly grid = new ResultGrid('Table rows')
  private readonly columnGrid = new ResultGrid('Table columns')
  private readonly search = h('input', { type: 'search', class: 'db-filter', placeholder: 'Filter rows', 'aria-label': 'Filter rows', onInput: () => this.debounced() })
  private readonly status = h('p', { class: 'db-status-line', role: 'status' })
  private readonly dataTab = h('button', { type: 'button', class: 'btn small', 'aria-pressed': 'true', onClick: () => this.mode('data') }, 'Data')
  private readonly columnsTab = h('button', { type: 'button', class: 'btn small', 'aria-pressed': 'false', onClick: () => this.mode('columns') }, 'Columns')
  private current: Mode = 'data'
  private readonly edits: GridEditor
  private summary = ''
  private rowsCut = false
  private editNote = ''
  private loaded = false
  private ticket = 0
  private timer: number | undefined

  constructor(readonly connection: DbConnectionInfo, readonly schema: string, readonly table: string, onQuery: () => void) {
    this.key = `table\0${connection.engine === 'sqlserver' ? connection.database : ''}\0${schema}\0${table}`
    const name = connection.engine === 'sqlite' || connection.engine === 'mongodb' ? table : `${schema}.${table}`
    this.title = connection.engine === 'sqlserver' ? `${name} · ${connection.database}` : name
    const query = h('button', { type: 'button', class: 'btn small', title: 'Write a query on this table' }, icon(ICONS.terminal), 'Query')
    query.addEventListener('click', onQuery)
    query.hidden = connection.engine === 'mongodb'
    this.edits = new GridEditor(this.grid, connection, () => this.el.dispatchEvent(new Event('input', { bubbles: true })), () => void this.load())
    const refresh = h('button', { type: 'button', class: 'icon-btn small', title: 'Reload rows', 'aria-label': 'Reload rows', onClick: () => void this.reload() }, icon(ICONS.refresh))
    this.grid.onChange = () => this.paintStatus()
    this.columnGrid.onChange = () => this.paintStatus()
    this.columnGrid.el.hidden = true
    this.el.append(
      h('div', { class: 'db-doc-bar' },
        h('div', { class: 'layout-switch db-modes', role: 'group', 'aria-label': 'Show' }, this.dataTab, this.columnsTab),
        this.search, h('span', { class: 'spacer' }), refresh, this.edits.addButton, query, exportButton(this.grid, () => ({ engine: connection.engine, schema: this.schema, table: this.table, name: this.table }), (m) => { this.notify(m) }, () => this.rowsCut)),
      this.edits.notice, this.grid.el, this.columnGrid.el, this.edits.panel, this.status)
  }

  show(visible: boolean): void {
    if (visible && !this.loaded) { this.loaded = true; void this.load() }
  }

  dispose(): void { this.ticket++; window.clearTimeout(this.timer); this.edits.dispose(); this.grid.destroy(); this.columnGrid.destroy() }

  confirmClose(): Promise<boolean> { return this.edits.confirmLeave('Close') }

  pendingChanges(): number { return this.edits.pending }

  private async reload(): Promise<void> {
    if (await this.edits.confirmLeave('Reload')) void this.load()
  }

  private debounced(): void {
    window.clearTimeout(this.timer)
    this.timer = window.setTimeout(() => this.grid.filter(this.search.value), 150)
  }

  private mode(mode: Mode): void {
    this.current = mode
    this.dataTab.setAttribute('aria-pressed', String(mode === 'data'))
    this.columnsTab.setAttribute('aria-pressed', String(mode === 'columns'))
    this.grid.el.hidden = mode !== 'data'
    this.columnGrid.el.hidden = mode !== 'columns'
    this.search.hidden = mode !== 'data'
    this.paintStatus()
  }

  private async load(): Promise<void> {
    const ticket = ++this.ticket
    this.edits.reset()
    this.editNote = ''
    this.status.textContent = 'Loading rows…'
    const [rows, columns] = await Promise.all([
      api.db.preview(this.connection.id, this.schema, this.table, this.connection.engine === 'sqlserver' ? this.connection.database : undefined).catch(() => null),
      dbState.columns(this.connection.id, this.schema, this.table, this.connection.engine === 'sqlserver' ? this.connection.database : undefined)
    ])
    if (ticket !== this.ticket) return
    this.columnGrid.set(['Column', 'Type', 'Null', 'Key'], 'error' in columns ? [] : columns.columns.map((c: DbColumn) => [c.name, c.type, c.nullable ? 'yes' : 'no', c.primary ? 'primary' : '']))
    if (!rows || !rows.ok) { this.grid.set([], []); this.summary = rows ? rows.error : 'Could not load rows.'; this.paintStatus(); return }
    const { result } = rows
    this.grid.set(result.columns, result.rows)
    this.rowsCut = result.truncated || result.rowCount >= BROWSE_ROWS
    this.grid.filter(this.search.value)
    void this.edits.attach({ columns: result.columns, rows: result.rows, origin: { schema: this.schema, table: this.table, columns: result.columns }, database: this.connection.engine === 'sqlserver' ? this.connection.database : undefined })
      .then((note) => { if (ticket === this.ticket) { this.editNote = note; this.paintStatus() } })
    this.summary = !result.rowCount ? 'This table has no rows.'
      : `${result.rowCount.toLocaleString()} ${result.rowCount === 1 ? 'row' : 'rows'}${result.truncated || result.rowCount >= BROWSE_ROWS ? ' (the first ones; query the table to see others)' : ''} · ${formatDuration(result.ms)}`
    this.paintStatus()
  }

  private notify(message: string): void {
    this.status.textContent = message
    if (message) window.setTimeout(() => this.paintStatus(), 4000)
  }

  private paintStatus(): void {
    this.status.textContent = this.current === 'data' ? gridStatus(this.grid, [this.summary, this.editNote].filter(Boolean).join(' · ')) : gridStatus(this.columnGrid, `${this.columnGrid.total} columns`)
  }
}
