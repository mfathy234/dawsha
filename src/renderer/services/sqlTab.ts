import { formatDuration, isWriteStatement, previewSql, toCsv, type DbQueryResult } from '../../shared/dbConnections'
import { api } from '../api'
import { confirmDialog } from '../components/dialogs'
import { h, icon, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'
import { connectionBar } from './dbBar'
import { addConnection } from './dbDialogs'
import { connectionSummary, DbSide, empty } from './dbExplorer'
import { dbState } from './dbState'
import { ResultGrid } from './resultGrid'
import { sqlEditor, type SqlEditor } from './sqlEditor'
import './servicesDatabase.css'

const sampleSql = (): string => {
  const c = dbState.current
  const { schema, table } = dbState.selection
  return c && table ? previewSql(c.engine, schema, table).replace(' FROM', '\nFROM').replace(' LIMIT', '\nLIMIT') + ';' : 'SELECT 1;'
}

/** Write SQL, run it with Ctrl+Enter, read the first 1000 rows and copy them as CSV. Writes never run without a read-only check and a confirm. */
export class SqlTab {
  readonly el = h('div', { class: 'svc-db' })
  private readonly bar = connectionBar()
  readonly toolbar = this.bar.el
  private readonly body = h('div', { class: 'svc-db-body' })
  private readonly grid = new ResultGrid('Query results')
  private readonly info = h('p', { class: 'svc-mut' })
  private readonly run = h('button', { type: 'button', class: 'btn primary small', title: 'Run query (Ctrl+Enter)' })
  private readonly reset = h('button', { type: 'button', class: 'btn small' }, 'Reset')
  private readonly historyButton = h('button', { type: 'button', class: 'btn small', 'aria-haspopup': 'menu' }, icon(ICONS.history), 'History')
  private readonly resultTitle = h('h4', {})
  private readonly copy = h('button', { type: 'button', class: 'btn small', hidden: true }, icon(ICONS.copy), 'Copy as CSV')
  private readonly message = h('p', { class: 'svc-note db-status-line', role: 'status' })
  private readonly side = new DbSide(() => this.onTable())
  private editor?: SqlEditor
  private edited = false
  private running = false
  private last?: DbQueryResult
  private active = false
  private menu: HTMLElement | null = null
  private readonly unlisten: () => void

  constructor() {
    this.run.addEventListener('click', () => (this.running ? void api.db.cancel() : void this.execute()))
    this.reset.addEventListener('click', () => { this.edited = false; this.editor?.setText(sampleSql()) })
    this.copy.addEventListener('click', () => void this.copyCsv())
    this.historyButton.addEventListener('click', () => void this.openHistory())
    this.paintRun()
    this.el.append(this.body)
    this.unlisten = dbState.listen(() => { if (this.active) this.build() })
  }

  show(visible: boolean): void {
    if (visible === this.active) return
    this.active = visible
    if (!visible) { this.closeMenu(); return }
    void dbState.load().then(() => { if (this.active) this.build() })
    this.build()
  }

  dispose(): void { this.unlisten(); this.bar.dispose(); this.side.dispose(); this.grid.destroy(); this.editor?.destroy(); this.closeMenu() }

  /** Called by Open in SQL, so the runner starts on the table that was being browsed. */
  prefill(): void { this.edited = false; if (this.editor) this.editor.setText(sampleSql()) }

  private onTable(): void { if (!this.edited && this.editor) this.editor.setText(sampleSql()) }

  private paintRun(): void {
    this.run.replaceChildren(icon(this.running ? ICONS.closeSmall : ICONS.play), this.running ? 'Stop' : 'Run query')
  }

  private build(): void {
    if (!dbState.loaded) { this.body.replaceChildren(h('p', { class: 'svc-note', role: 'status' }, 'Loading connections…')); return }
    if (!dbState.connections.length) { this.body.replaceChildren(empty(() => void addConnection('new'), () => void addConnection('discover'))); return }
    const connection = dbState.current
    this.info.textContent = connection?.engine === 'mongodb' ? '' : `${connectionSummary()}  ·  ${connection?.readOnly ? 'Writes are refused' : 'Writes ask first'}`
    if (connection?.engine === 'mongodb') {
      this.body.replaceChildren(this.side.el, h('section', { class: 'db-main' }, h('h3', {}, 'SQL query runner'),
        h('p', { class: 'svc-note' }, 'Choose a relational connection to run SQL. MongoDB uses collections: browse them in Databases.')))
      void this.side.reload()
      return
    }
    if (!this.editor) {
      this.editor = sqlEditor({ text: sampleSql(), label: 'SQL query', onRun: () => void this.execute(), onChange: () => { this.edited = true } })
    }
    this.body.replaceChildren(this.side.el, h('section', { class: 'db-main db-sql' },
      h('div', { class: 'db-head' }, h('h3', {}, 'Query 1'), h('div', { class: 'db-head-actions' }, this.historyButton, this.reset, this.run)),
      this.info, this.editor.el,
      h('div', { class: 'db-head' }, this.resultTitle, h('div', { class: 'db-head-actions' }, this.copy)),
      this.grid.el, this.message))
    void this.side.reload()
  }

  private async execute(): Promise<void> {
    const connection = dbState.current
    const sql = this.editor?.text().trim() ?? ''
    if (!connection || this.running || !sql) return
    let allowWrite = false
    if (isWriteStatement(sql)) {
      if (connection.readOnly) return this.fail(`${connection.name} is read only, so this statement was not run. Turn off read only on the connection to change data.`)
      const shown = sql.length > 2000 ? sql.slice(0, 2000) + '…' : sql
      allowWrite = await confirmDialog({
        title: `Run this statement on ${connection.name}?`,
        body: `It may change data or structure in ${connection.name}, and it cannot be undone from here.`,
        content: h('pre', { class: 'db-confirm-sql' }, shown),
        confirmLabel: `Run on ${connection.name}`
      })
      if (!allowWrite) return
    }
    this.running = true
    this.paintRun()
    this.message.textContent = 'Running…'
    try {
      const out = await api.db.query(connection.id, sql, allowWrite)
      if (!out.ok) return this.fail(out.error)
      this.last = out.result
      this.grid.set(out.result.columns, out.result.rows)
      const { result } = out
      this.resultTitle.textContent = result.columns.length
        ? `Results   ${result.rowCount.toLocaleString()} ${result.rowCount === 1 ? 'row' : 'rows'} · ${formatDuration(result.ms)}`
        : `Statement ran · ${result.affected ?? 0} ${result.affected === 1 ? 'row' : 'rows'} affected · ${formatDuration(result.ms)}`
      this.message.textContent = result.truncated ? 'Showing the first 1,000 rows. Add a WHERE or LIMIT to see others.' : ''
      this.copy.hidden = !result.columns.length
    } catch { this.fail('Dawsha could not reach the database service. Try again.') } finally {
      this.running = false
      this.paintRun()
    }
  }

  private fail(message: string): void {
    this.last = undefined
    this.grid.set([], [])
    this.copy.hidden = true
    this.resultTitle.textContent = 'Results'
    this.message.textContent = message
  }

  private async copyCsv(): Promise<void> {
    if (!this.last) return
    const csv = toCsv(this.last.columns, this.last.rows)
    try { await api.writeClipboard(csv) } catch { this.message.textContent = 'Could not copy the results.'; return }
    this.copy.replaceChildren(icon(ICONS.check), 'Copied')
    window.setTimeout(() => this.copy.replaceChildren(icon(ICONS.copy), 'Copy as CSV'), 1500)
  }

  private closeMenu(): void { this.menu?.remove(); this.menu = null }

  private async clearHistory(id: string, name: string): Promise<void> {
    this.closeMenu()
    const confirmed = await confirmDialog({
      title: `Clear the history of ${name}?`,
      body: `This forgets every statement you ran on "${name}" from this computer. The database itself is not changed.`,
      confirmLabel: `Clear history of ${name}`
    })
    if (confirmed) await api.db.clearHistory(id).catch(() => undefined)
  }

  private async openHistory(): Promise<void> {
    if (this.menu) return this.closeMenu()
    const connection = dbState.current
    if (!connection) return
    const entries = await api.db.history(connection.id).catch(() => [])
    this.menu = h('div', { class: 'popover menu floating db-menu db-history', role: 'menu' },
      ...(entries.length ? entries.slice(0, 30).map((entry) => h('button', {
        type: 'button', class: 'menu-item', role: 'menuitem', title: entry.sql,
        onClick: () => { this.edited = true; this.editor?.setText(entry.sql); this.closeMenu(); this.editor?.focus() }
      }, h('span', { class: 'db-history-sql' }, entry.sql.replace(/\s+/g, ' ').slice(0, 90)), h('small', {}, entry.error ? 'Failed' : `${entry.rows} rows · ${formatDuration(entry.ms)}`)))
        : [h('p', { class: 'db-note' }, 'Statements you run on this connection appear here.')]),
      ...(entries.length ? [h('button', { type: 'button', class: 'menu-item', role: 'menuitem', id: 'db-history-clear', onClick: () => void this.clearHistory(connection.id, connection.name) }, `Clear history of ${connection.name}`)] : []))
    document.body.append(this.menu)
    placeNearAnchor(this.menu, this.historyButton, 6)
    const close = (event: Event): void => {
      if (this.menu && !this.menu.contains(event.target as Node)) { this.closeMenu(); document.removeEventListener('pointerdown', close, true) }
    }
    document.addEventListener('pointerdown', close, true)
  }
}
