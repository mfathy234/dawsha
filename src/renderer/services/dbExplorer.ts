import { ENGINE_LABELS, type DbColumn, type DbTable } from '../../shared/dbConnections'
import { api } from '../api'
import { openContextMenu } from '../components/contextMenu'
import { selectMenu, syncSelectMenu } from '../components/selectMenu'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { connectionPicker } from './dbBar'
import { dbState } from './dbState'
import { SERVICE_ICONS } from './serviceIcons'

/** The one-line summary of the current connection: engine, address, database and access. */
export function connectionSummary(): string {
  const c = dbState.current
  if (!c) return ''
  return [ENGINE_LABELS[c.engine], c.address, c.database, c.readOnly ? 'Read only' : 'Read & write'].filter(Boolean).join('  ·  ')
}

export interface ExplorerHooks {
  /** A table was clicked (`keep` false) or double clicked (`keep` true). */
  open(schema: string, table: string, keep: boolean): void
  /** Query this table in a new query tab. */
  query(schema: string, table: string): void
}

/** The connection picker, the schema, a filter and the tables of the current connection; a table unfolds to its columns. */
export class DbExplorer {
  readonly el: HTMLElement
  private readonly picker = connectionPicker()
  private readonly databaseSelect = h('select', { 'aria-label': 'Database', onChange: () => dbState.selectDatabase(this.databaseSelect.value) })
  private readonly databaseBox = selectMenu(this.databaseSelect)
  private readonly schemaSelect = h('select', { 'aria-label': 'Schema', onChange: () => this.pickSchema(this.schemaSelect.value) })
  private readonly schemaBox = selectMenu(this.schemaSelect)
  private readonly refresh = h('button', { type: 'button', class: 'icon-btn small', title: 'Refresh tables', 'aria-label': 'Refresh tables', onClick: () => { dbState.refresh(); void this.reload() } }, icon(ICONS.refresh))
  private readonly label = h('span', { class: 'db-label' })
  private readonly filter = h('input', { type: 'search', placeholder: 'Filter tables', 'aria-label': 'Filter tables', onInput: () => this.debounced() })
  private readonly list = h('div', { class: 'db-tables', role: 'tree', 'aria-label': 'Tables' })
  private readonly note = h('p', { class: 'db-note', role: 'status' })
  private readonly expanded = new Set<string>()
  private readonly columns = new Map<string, DbColumn[] | string>()
  private timer: number | undefined
  private ticket = 0
  private generation = 0
  private schemas: string[] = []
  private tables: DbTable[] = []
  private active = ''

  constructor(private readonly hooks: ExplorerHooks) {
    this.el = h('aside', { class: 'db-side' }, this.picker.el, this.databaseBox, this.schemaBox,
      h('div', { class: 'db-side-head' }, this.label, this.refresh), this.filter, this.list, this.note)
  }

  dispose(): void { window.clearTimeout(this.timer); this.ticket++; this.generation++; this.picker.dispose() }

  /** Marks the table whose tab is on screen. */
  setActive(schema: string, table: string): void {
    this.active = table ? `${schema}\0${table}` : ''
    for (const row of this.list.querySelectorAll<HTMLElement>('.db-table')) row.setAttribute('aria-selected', String(row.dataset.key === this.active))
  }

  private debounced(): void {
    window.clearTimeout(this.timer)
    this.timer = window.setTimeout(() => void this.loadTables(), 150)
  }

  /** Loads the schemas of the current connection. Called when the page opens or the connection changes. */
  async reload(): Promise<void> {
    const ticket = ++this.ticket
    this.generation++
    const connection = dbState.current
    this.list.replaceChildren()
    this.expanded.clear()
    this.columns.clear()
    this.note.textContent = ''
    if (!connection) { this.label.textContent = 'Tables'; this.schemaBox.hidden = true; this.databaseBox.hidden = true; return }
    this.label.textContent = connection.engine === 'mongodb' ? 'Collections' : 'Tables'
    this.note.textContent = 'Loading…'
    let database = ''
    if (connection.engine === 'sqlserver') {
      const catalogs = await dbState.databases(connection.id)
      if (ticket !== this.ticket) return
      if ('error' in catalogs) { this.note.textContent = catalogs.error; this.databaseBox.hidden = true; return }
      this.databaseSelect.replaceChildren(...catalogs.databases.map((name) => h('option', { value: name }, name)))
      this.databaseSelect.value = dbState.database
      syncSelectMenu(this.databaseSelect)
      this.databaseBox.hidden = catalogs.databases.length < 2
      database = dbState.database
    } else this.databaseBox.hidden = true
    const out = await dbState.schemas(connection.id, database || undefined)
    if (ticket !== this.ticket) return
    if ('error' in out) { this.note.textContent = out.error; this.schemaBox.hidden = true; return }
    this.schemas = out.schemas
    const wanted = dbState.selection.schema
    const preferred = this.schemas.includes(wanted) ? wanted : this.schemas.find((s) => s === 'public' || s === 'dbo' || s === 'main' || s === connection.database) ?? this.schemas[0] ?? ''
    this.schemaSelect.replaceChildren(...this.schemas.map((s) => h('option', { value: s }, s)))
    this.schemaSelect.value = preferred
    syncSelectMenu(this.schemaSelect)
    this.schemaBox.hidden = this.schemas.length < 2
    dbState.selection = { schema: preferred, table: '' }
    this.filter.value = ''
    await this.loadTables()
  }

  private pickSchema(schema: string): void {
    dbState.selection = { schema, table: '' }
    this.filter.value = ''
    void this.loadTables()
  }

  private async loadTables(): Promise<void> {
    const connection = dbState.current
    const schema = dbState.selection.schema
    if (!connection || !schema) { this.list.replaceChildren(); this.note.textContent = this.schemas.length ? '' : 'No schemas found.'; return }
    const ticket = ++this.ticket
    const database = connection.engine === 'sqlserver' ? dbState.database : undefined
    const out = await dbState.tables(connection.id, schema, this.filter.value.trim(), database)
    if (ticket !== this.ticket) return
    if ('error' in out) { this.note.textContent = out.error; return }
    this.tables = out.list.tables
    this.note.textContent = out.list.more ? 'Showing the first 500. Type in the filter to narrow the list.' : this.tables.length ? '' : this.filter.value ? 'No tables match this filter.' : 'No tables found.'
    this.paint()
  }

  private paint(): void {
    const schema = dbState.selection.schema
    this.list.replaceChildren(...this.tables.map((t) => {
      const key = `${schema}\0${t.name}`
      const open = this.expanded.has(key)
      const row = h('div', {
        class: 'db-table', role: 'treeitem', tabindex: 0, 'data-key': key, 'data-table': t.name, 'aria-expanded': String(open), 'aria-selected': String(key === this.active),
        title: `Open ${t.name}. Double click keeps the tab.`
      },
      h('button', { type: 'button', class: 'db-twisty', tabindex: -1, 'aria-label': open ? `Hide columns of ${t.name}` : `Show columns of ${t.name}`, onClick: (event: Event) => { event.stopPropagation(); void this.toggle(t.name) } }, icon(open ? ICONS.chevronDown : ICONS.chevronRight)),
      icon(SERVICE_ICONS.table), h('span', { class: 'db-table-name' }, t.name), t.kind === 'view' ? h('small', {}, 'view') : null)
      row.addEventListener('click', () => this.hooks.open(schema, t.name, false))
      row.addEventListener('dblclick', () => this.hooks.open(schema, t.name, true))
      row.addEventListener('keydown', (event) => this.key(event, t.name))
      row.addEventListener('contextmenu', (event) => this.menu(event, t.name))
      return open ? h('div', { class: 'db-node' }, row, this.columnList(key)) : row
    }))
  }

  private columnList(key: string): HTMLElement {
    const out = this.columns.get(key)
    if (out === undefined) return h('p', { class: 'db-note db-columns' }, 'Loading columns…')
    if (typeof out === 'string') return h('p', { class: 'db-note db-columns' }, out)
    return h('div', { class: 'db-columns', role: 'group' }, ...out.map((c) =>
      h('div', { class: 'db-column', title: `${c.name}: ${c.type}${c.nullable ? '' : ', not null'}${c.primary ? ', primary key' : ''}` },
        icon(c.primary ? SERVICE_ICONS.key : SERVICE_ICONS.column), h('span', {}, c.name), h('small', {}, c.type))))
  }

  private async toggle(table: string): Promise<void> {
    const schema = dbState.selection.schema
    const key = `${schema}\0${table}`
    if (this.expanded.delete(key)) { this.paint(); return }
    this.expanded.add(key)
    this.paint()
    const connection = dbState.current
    if (!connection || this.columns.has(key)) return
    const requestGeneration = this.generation
    const database = connection.engine === 'sqlserver' ? dbState.database : undefined
    const out = await dbState.columns(connection.id, schema, table, database)
    if (this.generation !== requestGeneration) return
    this.columns.set(key, 'error' in out ? out.error : out.columns)
    if (this.expanded.has(key)) this.paint()
    this.focusRow(key)
  }

  private focusRow(key: string): void {
    for (const row of this.list.querySelectorAll<HTMLElement>('.db-table')) if (row.dataset.key === key) row.focus()
  }

  private key(event: KeyboardEvent, table: string): void {
    const rows = [...this.list.querySelectorAll<HTMLElement>('.db-table')]
    const index = rows.indexOf(event.currentTarget as HTMLElement)
    const key = `${dbState.selection.schema}\0${table}`
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') { event.preventDefault(); rows[index + (event.key === 'ArrowDown' ? 1 : -1)]?.focus() }
    else if (event.key === 'Enter') this.hooks.open(dbState.selection.schema, table, true)
    else if (event.key === 'ArrowRight' && !this.expanded.has(key)) void this.toggle(table)
    else if (event.key === 'ArrowLeft' && this.expanded.has(key)) void this.toggle(table)
  }

  private menu(event: MouseEvent, table: string): void {
    event.preventDefault()
    const schema = dbState.selection.schema
    const sql = dbState.current?.engine !== 'mongodb'
    openContextMenu({
      x: event.clientX, y: event.clientY, label: table, returnFocus: event.currentTarget as HTMLElement,
      entries: [
        { label: 'Open', run: () => this.hooks.open(schema, table, true) },
        ...(sql ? [{ label: 'Query in a new tab', run: () => this.hooks.query(schema, table) }] : []),
        { label: this.expanded.has(`${schema}\0${table}`) ? 'Hide columns' : 'Show columns', run: () => void this.toggle(table) },
        'separator',
        { label: 'Copy name', run: () => void api.writeClipboard(table).catch(() => undefined) }
      ]
    })
  }
}

export function empty(onNew: () => void, onDiscover: () => void): HTMLElement {
  return h('div', { class: 'db-empty' },
    h('h3', {}, 'No database connections yet'),
    h('p', {}, 'Add a SQL Server, PostgreSQL, MySQL, SQLite or MongoDB connection to browse its tables and run queries.'),
    h('div', { class: 'svc-actions' },
      h('button', { type: 'button', class: 'btn primary', onClick: onNew }, 'New connection'),
      h('button', { type: 'button', class: 'btn', onClick: onDiscover }, 'Discover local databases')))
}
