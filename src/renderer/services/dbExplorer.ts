import { ENGINE_LABELS, type DbColumn, type DbTable } from '../../shared/dbConnections'
import { selectMenu, syncSelectMenu } from '../components/selectMenu'
import { h, icon } from '../dom'
import { dbState } from './dbState'
import { SERVICE_ICONS } from './serviceIcons'

/** The one-line summary under a view's title: engine, address, database and access. */
export function connectionSummary(): string {
  const c = dbState.current
  if (!c) return ''
  return [ENGINE_LABELS[c.engine], c.address, c.database, c.readOnly ? 'Read only' : 'Read & write'].filter(Boolean).join('  ·  ')
}

/** Schemas, tables and columns of the current connection, one level loaded per expand and cached by `dbState`. */
export class DbSide {
  readonly el: HTMLElement
  private readonly schemaSelect = h('select', { 'aria-label': 'Schema', onChange: () => this.pickSchema(this.schemaSelect.value) })
  private readonly schemaBox = selectMenu(this.schemaSelect)
  private readonly label = h('div', { class: 'db-label' })
  private readonly filter = h('input', { type: 'search', placeholder: 'Filter tables', 'aria-label': 'Filter tables', onInput: () => this.debounced() })
  private readonly list = h('div', { class: 'db-tables' })
  private readonly note = h('p', { class: 'db-note', role: 'status' })
  private readonly columns = h('div', { class: 'db-columns' })
  private timer: number | undefined
  private ticket = 0
  private schemas: string[] = []
  private tables: DbTable[] = []

  constructor(private readonly onTable: (schema: string, table: string) => void) {
    this.el = h('aside', { class: 'db-side' }, this.label, this.schemaBox, this.filter, this.list, this.note, h('div', { class: 'db-label' }, 'Columns'), this.columns)
  }

  private debounced(): void {
    window.clearTimeout(this.timer)
    this.timer = window.setTimeout(() => void this.loadTables(), 150)
  }

  dispose(): void { window.clearTimeout(this.timer); this.ticket++ }

  /** Loads the schema list of the current connection. Called when a tab opens or the connection changes. */
  async reload(): Promise<void> {
    const ticket = ++this.ticket
    const connection = dbState.current
    this.list.replaceChildren()
    this.columns.replaceChildren()
    this.note.textContent = ''
    if (!connection) { this.label.textContent = 'Tables'; this.schemaBox.hidden = true; return }
    this.label.textContent = connection.engine === 'mongodb' ? 'Collections' : 'Schema / Tables'
    this.note.textContent = 'Loading…'
    const out = await dbState.schemas(connection.id)
    if (ticket !== this.ticket) return
    if ('error' in out) { this.note.textContent = out.error; this.schemaBox.hidden = true; return }
    this.schemas = out.schemas
    const wanted = dbState.selection.schema
    const preferred = this.schemas.includes(wanted) ? wanted : this.schemas.find((s) => s === 'public' || s === 'dbo' || s === 'main' || s === connection.database) ?? this.schemas[0] ?? ''
    this.schemaSelect.replaceChildren(...this.schemas.map((s) => h('option', { value: s }, s)))
    this.schemaSelect.value = preferred
    syncSelectMenu(this.schemaSelect)
    this.schemaBox.hidden = this.schemas.length < 2
    dbState.selection = { schema: preferred, table: dbState.selection.schema === preferred ? dbState.selection.table : '' }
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
    const out = await dbState.tables(connection.id, schema, this.filter.value.trim())
    if (ticket !== this.ticket) return
    if ('error' in out) { this.note.textContent = out.error; return }
    this.tables = out.list.tables
    this.note.textContent = out.list.more ? 'Showing the first 500. Type in the filter to narrow the list.' : this.tables.length ? '' : this.filter.value ? 'No tables match this filter.' : 'No tables found.'
    if (!this.tables.some((t) => t.name === dbState.selection.table)) dbState.selection = { schema, table: this.tables[0]?.name ?? '' }
    this.paintTables()
    this.onTable(schema, dbState.selection.table)
    void this.loadColumns()
  }

  private paintTables(): void {
    this.list.replaceChildren(...this.tables.map((t) => h('button', {
      type: 'button', class: 'db-table', 'aria-pressed': String(t.name === dbState.selection.table), 'data-table': t.name,
      onClick: () => {
        dbState.selection = { schema: dbState.selection.schema, table: t.name }
        this.paintTables()
        this.onTable(dbState.selection.schema, t.name)
        void this.loadColumns()
      }
    }, icon(SERVICE_ICONS.table), t.name, t.kind === 'view' ? h('small', {}, 'view') : null)))
  }

  private async loadColumns(): Promise<void> {
    const connection = dbState.current
    const { schema, table } = dbState.selection
    if (!connection || !table) { this.columns.replaceChildren(); return }
    const ticket = this.ticket
    const out = await dbState.columns(connection.id, schema, table)
    if (ticket !== this.ticket || table !== dbState.selection.table) return
    this.columns.replaceChildren(...('error' in out ? [h('p', { class: 'db-note' }, out.error)] : out.columns.map((c: DbColumn) =>
      h('div', { class: 'db-column', title: `${c.type}${c.nullable ? '' : ' · not null'}` }, icon(c.primary ? SERVICE_ICONS.key : SERVICE_ICONS.column), h('span', {}, c.name), h('small', {}, c.type)))))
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
