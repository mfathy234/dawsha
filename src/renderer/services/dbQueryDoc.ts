import { formatDuration, isWriteStatement, type DbConnectionInfo } from '../../shared/dbConnections'
import { api } from '../api'
import { confirmDialog } from '../components/dialogs'
import { h, icon, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'
import { copyCsvButton, gridStatus, type DbDoc } from './dbDoc'
import { GridEditor } from './gridEdit'
import { ResultGrid } from './resultGrid'
import { sqlEditor, type SqlEditor } from './sqlEditor'
import { statementAt } from './sqlStatements'

const MIN_PANE = 90
let editorHeight = 220

/**
 * A query tab: the editor above, the results below and a bar between them to drag. Ctrl+Enter runs the selection,
 * or the whole text when nothing is selected. Writes never run without a read-only check and a confirm.
 */
export class QueryDoc implements DbDoc {
  readonly kind = 'query'
  readonly key: string
  readonly el = h('section', { class: 'db-doc db-sql' })
  keep = true
  title: string
  private readonly editor: SqlEditor
  private readonly grid = new ResultGrid('Query results')
  private readonly run = h('button', { type: 'button', class: 'btn primary small', title: 'Run the selection, or the statement at the cursor (Ctrl+Enter)' })
  private readonly historyButton = h('button', { type: 'button', class: 'btn small', 'aria-haspopup': 'menu' }, icon(ICONS.history), 'History')
  private readonly copy: HTMLButtonElement
  private readonly edits: GridEditor
  private lastSql = ''
  private editNote = ''
  private readonly status = h('p', { class: 'db-status-line', role: 'status' })
  private readonly error = h('div', { class: 'db-error', role: 'alert', hidden: true })
  private readonly split = h('div', { class: 'db-split', role: 'separator', 'aria-orientation': 'horizontal', 'aria-label': 'Resize the editor', tabindex: 0 })
  private summary = 'Press Ctrl+Enter to run.'
  private running = false
  private menu: HTMLElement | null = null

  constructor(private readonly connection: DbConnectionInfo, index: number, text: string) {
    this.key = `query\0${connection.engine === 'sqlserver' ? connection.database : ''}\0${index}`
    this.title = connection.engine === 'sqlserver' ? `Query ${index} · ${connection.database}` : `Query ${index}`
    this.editor = sqlEditor({ text, label: 'SQL query', onRun: () => void this.execute() })
    this.editor.el.style.height = `${editorHeight}px`
    this.copy = copyCsvButton(this.grid, (m) => { this.status.textContent = m })
    this.copy.hidden = true
    this.edits = new GridEditor(this.grid, connection, () => this.el.dispatchEvent(new Event('input', { bubbles: true })), () => void this.execute(this.lastSql))
    this.grid.onChange = () => this.paintStatus()
    this.run.addEventListener('click', () => (this.running ? void api.db.cancel() : void this.execute()))
    this.historyButton.addEventListener('click', () => void this.openHistory())
    this.split.addEventListener('pointerdown', (event) => this.drag(event))
    this.split.addEventListener('keydown', (event) => this.nudge(event))
    this.paintRun()
    this.el.append(
      h('div', { class: 'db-doc-bar' }, this.run, this.historyButton, h('span', { class: 'db-access' }, connection.readOnly ? 'Read only: writes are refused' : 'Writes ask first'), h('span', { class: 'spacer' }), this.edits.addButton, this.copy),
      this.editor.el, this.split, this.edits.notice, this.grid.el, this.edits.panel, this.error, this.status)
    this.paintStatus()
  }

  show(visible: boolean): void {
    if (!visible) this.closeMenu()
    else requestAnimationFrame(() => this.editor.focus())
  }

  dispose(): void { this.editor.destroy(); this.edits.dispose(); this.grid.destroy(); this.closeMenu() }

  confirmClose(): Promise<boolean> { return this.edits.confirmLeave('Close') }

  pendingChanges(): number { return this.edits.pending }

  private paintRun(): void {
    this.run.replaceChildren(icon(this.running ? ICONS.closeSmall : ICONS.play), this.running ? 'Stop' : 'Run')
  }

  private paintStatus(): void { this.status.textContent = gridStatus(this.grid, [this.summary, this.editNote].filter(Boolean).join(' · ')) }

  private drag(event: PointerEvent): void {
    event.preventDefault()
    const startY = event.clientY
    const start = this.editor.el.offsetHeight
    const room = this.el.clientHeight - 140
    const move = (e: PointerEvent): void => this.resize(Math.max(MIN_PANE, Math.min(room, start + e.clientY - startY)))
    const up = (): void => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up) }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
  }

  private nudge(event: KeyboardEvent): void {
    if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return
    event.preventDefault()
    this.resize(Math.max(MIN_PANE, this.editor.el.offsetHeight + (event.key === 'ArrowDown' ? 24 : -24)))
  }

  private resize(height: number): void {
    editorHeight = height
    this.editor.el.style.height = `${height}px`
  }

  private async execute(again?: string): Promise<void> {
    const connection = this.connection
    const sql = (again ?? (this.editor.selection() || statementAt(this.editor.text(), this.editor.cursor()))).trim()
    if (this.running || !sql) return
    if (!again && !(await this.edits.confirmLeave('Run the query'))) return
    const target = connection.engine === 'sqlserver' ? `${connection.name} · ${connection.database}` : connection.name
    let allowWrite = false
    if (isWriteStatement(sql)) {
      if (connection.readOnly) return this.fail(`${target} is read only, so this statement was not run. Turn off read only on the connection to change data.`)
      const shown = sql.length > 2000 ? sql.slice(0, 2000) + '…' : sql
      allowWrite = await confirmDialog({
        title: `Run this statement on ${target}?`,
        body: `It may change data or structure in ${target}, and it cannot be undone from here.`,
        content: h('pre', { class: 'db-confirm-sql' }, shown),
        confirmLabel: `Run on ${target}`
      })
      if (!allowWrite) return
    }
    this.running = true
    this.lastSql = sql
    this.showError(null)
    this.paintRun()
    this.summary = 'Running…'
    this.paintStatus()
    try {
      const out = await api.db.query(connection.id, sql, allowWrite, connection.engine === 'sqlserver' ? connection.database : undefined)
      if (!out.ok) return this.fail(out.error)
      const { result } = out
      this.showError(null)
      this.edits.reset()
      this.grid.set(result.columns, result.rows)
      this.editNote = ''
      void this.edits.attach({ columns: result.columns, rows: result.rows, origin: result.origin, database: connection.engine === 'sqlserver' ? connection.database : undefined })
        .then((note) => { if (note && this.lastSql === sql) { this.editNote = note; this.paintStatus() } })
      const rows = `${result.rowCount.toLocaleString()} ${result.rowCount === 1 ? 'row' : 'rows'}`
      this.summary = result.columns.length
        ? `${rows} · ${formatDuration(result.ms)}${result.truncated ? ' · showing the first 1,000 rows; add a WHERE or LIMIT to see others' : ''}`
        : `Statement ran · ${result.affected ?? 0} ${result.affected === 1 ? 'row' : 'rows'} affected · ${formatDuration(result.ms)}`
      this.copy.hidden = !result.columns.length
      this.paintStatus()
    } catch { this.fail('Dawsha could not reach the database service. Try again.') } finally {
      this.running = false
      this.paintRun()
    }
  }

  private fail(message: string): void {
    this.edits.reset()
    this.grid.set([], [])
    this.copy.hidden = true
    this.showError(message)
    this.summary = 'Not run'
    this.paintStatus()
  }

  private showError(message: string | null): void {
    this.error.hidden = message === null
    this.grid.el.hidden = message !== null
    this.error.replaceChildren(...(message === null ? [] : [h('strong', {}, 'The statement did not run'), h('pre', {}, message)]))
  }

  private closeMenu(): void { this.menu?.remove(); this.menu = null }

  private async clearHistory(): Promise<void> {
    this.closeMenu()
    const { id, name } = this.connection
    const confirmed = await confirmDialog({
      title: `Clear the history of ${name}?`,
      body: `This forgets every statement you ran on "${name}" from this computer. The database itself is not changed.`,
      confirmLabel: `Clear history of ${name}`
    })
    if (confirmed) await api.db.clearHistory(id).catch(() => undefined)
  }

  private async openHistory(): Promise<void> {
    if (this.menu) return this.closeMenu()
    const entries = await api.db.history(this.connection.id).catch(() => [])
    this.menu = h('div', { class: 'popover menu floating db-menu db-history', role: 'menu' },
      ...(entries.length ? entries.slice(0, 30).map((entry) => h('button', {
        type: 'button', class: 'menu-item', role: 'menuitem', title: entry.sql,
        onClick: () => { this.editor.setText(entry.sql); this.closeMenu(); this.editor.focus() }
      }, h('span', { class: 'db-history-sql' }, entry.sql.replace(/\s+/g, ' ').slice(0, 90)), h('small', {}, entry.error ? 'Failed' : `${entry.rows} rows · ${formatDuration(entry.ms)}`)))
        : [h('p', { class: 'db-note' }, 'Statements you run on this connection appear here.')]),
      ...(entries.length ? [h('button', { type: 'button', class: 'menu-item', role: 'menuitem', id: 'db-history-clear', onClick: () => void this.clearHistory() }, `Clear history of ${this.connection.name}`)] : []))
    document.body.append(this.menu)
    placeNearAnchor(this.menu, this.historyButton, 6)
    const close = (event: Event): void => {
      if (this.menu && !this.menu.contains(event.target as Node)) { this.closeMenu(); document.removeEventListener('pointerdown', close, true) }
    }
    document.addEventListener('pointerdown', close, true)
  }
}
