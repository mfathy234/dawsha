import { formatDuration, isWriteStatement, type DbConnectionInfo } from '../../shared/dbConnections'
import { api } from '../api'
import type { DbSavedQuery } from '../../shared/dbApi'
import { confirmDialog, promptDialog } from '../components/dialogs'
import { h, icon, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'
import { exportButton, gridStatus, popMenu, type DbDoc } from './dbDoc'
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
  private readonly explainButton = h('button', { type: 'button', class: 'btn small', title: 'Show how the database would run this query, without running it' }, 'Explain')
  private readonly savedButton = h('button', { type: 'button', class: 'btn small', 'aria-haspopup': 'menu', title: 'Queries saved on this connection' }, icon(ICONS.file), 'Saved')
  private readonly plan = h('div', { class: 'db-plan', hidden: true, role: 'region', 'aria-label': 'Execution plan' })
  private readonly historyButton = h('button', { type: 'button', class: 'btn small', 'aria-haspopup': 'menu' }, icon(ICONS.history), 'History')
  private readonly copy: HTMLButtonElement
  private readonly edits: GridEditor
  private lastSql = ''
  private rowsCut = false
  private lastOrigin: { schema: string; table: string } | undefined
  private editNote = ''
  private readonly status = h('p', { class: 'db-status-line', role: 'status' })
  private readonly error = h('div', { class: 'db-error', role: 'alert', hidden: true })
  private readonly split = h('div', { class: 'db-split', role: 'separator', 'aria-orientation': 'horizontal', 'aria-label': 'Resize the editor', tabindex: 0 })
  private summary = 'Press Ctrl+Enter to run.'
  private running = false
  private menu: HTMLElement | null = null
  private closeSaved: (() => void) | null = null

  constructor(private readonly connection: DbConnectionInfo, index: number, text: string) {
    this.key = `query\0${connection.engine === 'sqlserver' ? connection.database : ''}\0${index}`
    this.title = connection.engine === 'sqlserver' ? `Query ${index} · ${connection.database}` : `Query ${index}`
    this.editor = sqlEditor({ text, label: 'SQL query', onRun: () => void this.execute() })
    this.editor.el.style.height = `${editorHeight}px`
    this.copy = exportButton(this.grid, () => ({ engine: connection.engine, schema: this.lastOrigin?.schema, table: this.lastOrigin?.table, name: this.lastOrigin?.table ?? this.title }), (m) => { this.notify(m) }, () => this.rowsCut)
    this.copy.hidden = true
    this.edits = new GridEditor(this.grid, connection, () => this.el.dispatchEvent(new Event('input', { bubbles: true })), () => void this.execute(this.lastSql))
    this.grid.onChange = () => this.paintStatus()
    this.run.addEventListener('click', () => (this.running ? void api.db.cancel() : void this.execute()))
    this.explainButton.addEventListener('click', () => void this.explain())
    this.savedButton.addEventListener('click', () => void this.openSaved())
    this.historyButton.addEventListener('click', () => void this.openHistory())
    this.split.addEventListener('pointerdown', (event) => this.drag(event))
    this.split.addEventListener('keydown', (event) => this.nudge(event))
    this.paintRun()
    this.el.append(
      h('div', { class: 'db-doc-bar' }, this.run, this.explainButton, this.savedButton, this.historyButton, h('span', { class: 'db-access' }, connection.readOnly ? 'Read only: writes are refused' : 'Writes ask first'), h('span', { class: 'spacer' }), this.edits.addButton, this.copy),
      this.editor.el, this.split, this.edits.notice, this.grid.el, this.plan, this.edits.panel, this.error, this.status)
    this.paintStatus()
  }

  show(visible: boolean): void {
    if (!visible) { this.closeMenu(); this.closeSaved?.() }
    else requestAnimationFrame(() => this.editor.focus())
  }

  dispose(): void { this.editor.destroy(); this.edits.dispose(); this.grid.destroy(); this.closeMenu(); this.closeSaved?.() }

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
      this.rowsCut = result.truncated
      this.lastOrigin = result.origin ? { schema: result.origin.schema, table: result.origin.table } : undefined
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

  private notify(message: string): void {
    this.status.textContent = message
    if (message) window.setTimeout(() => this.paintStatus(), 4000)
  }

  /** The plan of the selected statement, or the one at the cursor. Nothing is run, so no confirmation is needed. */
  private async explain(): Promise<void> {
    const connection = this.connection
    const sql = (this.editor.selection() || statementAt(this.editor.text(), this.editor.cursor())).trim()
    if (this.running || !sql) return
    this.running = true
    this.explainButton.disabled = true
    this.paintRun()
    this.summary = 'Planning…'
    this.paintStatus()
    try {
      const out = await api.db.explain(connection.id, sql, connection.engine === 'sqlserver' ? connection.database : undefined)
      if (!out.ok) return this.planFailed(out.error)
      this.showError(null)
      this.plan.replaceChildren(h('strong', {}, 'Execution plan'), h('pre', {}, out.plan))
      this.plan.hidden = false
      this.grid.el.hidden = true
      this.summary = `Plan only, the query was not run · ${formatDuration(out.ms)}`
      this.paintStatus()
    } catch { this.planFailed('Dawsha could not reach the database service. Try again.') } finally {
      this.running = false
      this.explainButton.disabled = false
      this.paintRun()
    }
  }

  private planFailed(message: string): void {
    this.showError(message, 'The plan could not be shown')
    this.summary = 'No plan'
    this.paintStatus()
  }

  private fail(message: string): void {
    this.edits.reset()
    this.grid.set([], [])
    this.copy.hidden = true
    this.showError(message)
    this.summary = 'Not run'
    this.paintStatus()
  }

  private showError(message: string | null, title = 'The statement did not run'): void {
    this.error.hidden = message === null
    this.grid.el.hidden = message !== null
    this.plan.hidden = true
    this.error.replaceChildren(...(message === null ? [] : [h('strong', {}, title), h('pre', {}, message)]))
  }

  private async openSaved(): Promise<void> {
    if (this.closeSaved) return this.closeSaved()
    const { id, name } = this.connection
    const listed = await api.db.savedList(id).catch(() => null)
    const close = (): void => { this.closeSaved?.() }
    const queries = listed?.ok ? listed.queries : []
    const items: HTMLElement[] = [
      h('button', { type: 'button', class: 'menu-item', role: 'menuitem', onClick: () => { close(); void this.saveCurrent() } }, 'Save this query…'),
      ...(listed && !listed.ok ? [h('p', { class: 'db-note' }, listed.error)] : []),
      ...(listed?.ok && !queries.length ? [h('p', { class: 'db-note' }, `Queries you save on ${name} appear here.`)] : []),
      ...queries.map((query) => h('div', { class: 'db-menu-row' },
        h('button', {
          type: 'button', class: 'menu-item db-menu-pick', role: 'menuitem', title: query.sql,
          onClick: () => { this.editor.setText(query.sql); close(); this.editor.focus() }
        }, h('span', {}, h('b', {}, query.name), h('small', {}, query.sql.replace(/\s+/g, ' ').slice(0, 70)))),
        h('button', {
          type: 'button', class: 'icon-btn small', title: `Delete ${query.name}`, 'aria-label': `Delete saved query ${query.name}`,
          onClick: () => { close(); void this.deleteSaved(query) }
        }, icon(ICONS.close))))
    ]
    const closeMenu = popMenu(this.savedButton, items, 'db-saved')
    this.closeSaved = () => { closeMenu(); this.closeSaved = null }
  }

  private async saveCurrent(): Promise<void> {
    const { id, name: connectionName } = this.connection
    const sql = (this.editor.selection() || this.editor.text()).trim()
    if (!sql) { this.notify('Write a query to save first.'); return }
    const name = await promptDialog({
      title: `Save this query on ${connectionName}`, label: 'Name', confirmLabel: 'Save query', initial: sql.replace(/\s+/g, ' ').slice(0, 40),
      hint: 'It is saved for this connection only, on this computer.',
      validate: (value) => (value.trim() && value.trim().length <= 80 ? null : 'Give the query a name of up to 80 characters.')
    })
    if (!name) return
    const existing = await api.db.savedList(id).then((out) => (out.ok ? out.queries.find((q) => q.name.toLowerCase() === name.toLowerCase()) : undefined)).catch(() => undefined)
    if (existing && !(await confirmDialog({
      title: `Replace ${existing.name}?`,
      body: `"${existing.name}" is already saved on ${connectionName}. Saving replaces its statement with this one.`,
      content: h('pre', { class: 'db-confirm-sql' }, existing.sql.length > 1000 ? existing.sql.slice(0, 1000) + '…' : existing.sql),
      confirmLabel: `Replace ${existing.name}`
    }))) return
    const out = await api.db.savedSave(id, name, sql, existing?.id).catch(() => null)
    this.notify(!out ? 'Could not save the query.' : out.ok ? `Saved "${out.query.name}".` : out.error)
  }

  private async deleteSaved(query: DbSavedQuery): Promise<void> {
    const { id, name } = this.connection
    const confirmed = await confirmDialog({
      title: `Delete ${query.name}?`,
      body: `This removes the saved query "${query.name}" from ${name}. The database itself is not changed.`,
      content: h('pre', { class: 'db-confirm-sql' }, query.sql.length > 1000 ? query.sql.slice(0, 1000) + '…' : query.sql),
      confirmLabel: `Delete ${query.name}`
    })
    if (!confirmed) return
    const out = await api.db.savedRemove(id, query.id).catch(() => null)
    this.notify(!out ? 'Could not delete the query.' : out.ok ? `Deleted "${query.name}".` : out.error)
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
