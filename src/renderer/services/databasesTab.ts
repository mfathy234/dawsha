import { formatDuration, type DbQueryResult } from '../../shared/dbConnections'
import { api } from '../api'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { connectionBar } from './dbBar'
import { addConnection } from './dbDialogs'
import { connectionSummary, DbSide, empty } from './dbExplorer'
import { dbState } from './dbState'
import { ResultGrid } from './resultGrid'
import './servicesDatabase.css'

/** Browse the current connection's tables and preview their first rows. */
export class DatabasesTab {
  readonly el = h('div', { class: 'svc-db' })
  private readonly bar = connectionBar()
  private readonly body = h('div', { class: 'svc-db-body' })
  private readonly grid = new ResultGrid('Table rows')
  private readonly title = h('h3', {})
  private readonly info = h('p', { class: 'svc-mut' })
  private readonly search = h('input', { type: 'search', placeholder: 'Filter rows', 'aria-label': 'Filter rows', onInput: () => this.debounced() })
  private readonly status = h('p', { class: 'svc-note db-status-line', role: 'status' })
  private readonly openSql = h('button', { type: 'button', class: 'btn primary small' }, icon(ICONS.terminal), 'Open in SQL')
  private readonly refresh = h('button', { type: 'button', class: 'btn small icon-only', 'aria-label': 'Reload tables', title: 'Reload tables' }, icon(ICONS.refresh))
  private readonly side = new DbSide((schema, table) => void this.preview(schema, table))
  private active = false
  private ticket = 0
  private total = 0
  private ms = ''
  private timer: number | undefined
  private readonly unlisten: () => void

  constructor(openInSql: () => void) {
    this.openSql.addEventListener('click', openInSql)
    this.refresh.addEventListener('click', () => { dbState.refresh() })
    this.el.append(this.bar.el, this.body)
    this.unlisten = dbState.listen(() => { if (this.active) this.build() })
  }

  show(visible: boolean): void {
    if (visible === this.active) return
    this.active = visible
    if (!visible) { this.ticket++; return }
    void dbState.load().then(() => { if (this.active) this.build() })
    this.build()
  }

  dispose(): void { this.unlisten(); this.bar.dispose(); this.side.dispose(); this.grid.destroy(); window.clearTimeout(this.timer) }

  private debounced(): void {
    window.clearTimeout(this.timer)
    this.timer = window.setTimeout(() => { this.grid.filter(this.search.value); this.countLine() }, 150)
  }

  private build(): void {
    if (!dbState.loaded) { this.body.replaceChildren(h('p', { class: 'svc-note', role: 'status' }, 'Loading connections…')); return }
    if (!dbState.connections.length) { this.body.replaceChildren(empty(() => void addConnection('new'), () => void addConnection('discover'))); return }
    this.info.textContent = connectionSummary()
    this.openSql.hidden = dbState.current?.engine === 'mongodb'
    this.body.replaceChildren(this.side.el, h('section', { class: 'db-main' },
      h('div', { class: 'db-head' }, this.title, h('div', { class: 'db-head-actions' }, this.refresh, this.openSql)),
      this.info, this.search, this.grid.el, this.status))
    void this.side.reload()
  }

  private async preview(schema: string, table: string): Promise<void> {
    const connection = dbState.current
    const ticket = ++this.ticket
    this.title.textContent = table ? (connection?.engine === 'sqlite' || connection?.engine === 'mongodb' ? table : `${schema}.${table}`) : 'Select a table'
    if (!connection || !table) { this.total = 0; this.grid.set([], []); this.status.textContent = ''; return }
    this.status.textContent = 'Loading rows…'
    const out = await api.db.preview(connection.id, schema, table).catch(() => null)
    if (ticket !== this.ticket) return
    if (!out || !out.ok) { this.total = 0; this.grid.set([], []); this.status.textContent = out ? out.error : 'Could not load rows.'; return }
    this.show_result(out.result)
  }

  private show_result(result: DbQueryResult): void {
    this.total = result.rowCount
    this.ms = formatDuration(result.ms)
    this.grid.set(result.columns, result.rows)
    this.grid.filter(this.search.value)
    this.countLine()
  }

  private countLine(): void {
    if (!this.total) { this.status.textContent = 'This table has no rows.'; return }
    const shown = this.grid.count
    this.status.textContent = shown === this.total ? `First ${this.total.toLocaleString()} rows · ${this.ms}` : `${shown.toLocaleString()} of the first ${this.total.toLocaleString()} rows match · ${this.ms}`
  }
}
