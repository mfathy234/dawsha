import { previewSql } from '../../shared/dbConnections'
import { confirmDialog } from '../components/dialogs'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { dbAskAgentButton } from './dbAskAgent'
import { addConnection } from './dbDialogs'
import type { DbDoc } from './dbDoc'
import { connectionSummary, DbExplorer, empty } from './dbExplorer'
import { QueryDoc } from './dbQueryDoc'
import { dbState } from './dbState'
import { TableDoc } from './dbTableDoc'
import { SERVICE_ICONS } from './serviceIcons'
import './servicesDatabase.css'

const QUERY_ROWS = 100

/**
 * The database workspace: the explorer on the left, and on the right one tab per table or query. A click on a
 * table opens it in a tab that the next click replaces; a double click, or a sort or filter, keeps it.
 */
export class DatabasesTab {
  readonly el = h('div', { class: 'svc-db' })
  private readonly newQuery = h('button', { type: 'button', class: 'btn small', title: 'Open a new query tab' }, icon(ICONS.plus), 'New query')
  private readonly newConnection = h('button', { type: 'button', class: 'btn small', onClick: () => void addConnection('new') }, icon(ICONS.plus), 'New connection')
  private readonly askAgent = dbAskAgentButton()
  readonly toolbar = h('div', { class: 'svc-tools db-toolbar' }, this.newQuery, this.newConnection, this.askAgent.el)
  private readonly body = h('div', { class: 'svc-db-body' })
  private readonly strip = h('div', { class: 'files-tabs db-doc-tabs', role: 'tablist', 'aria-label': 'Open tables and queries' })
  private readonly stage = h('div', { class: 'db-stage' })
  private readonly main = h('section', { class: 'db-main' }, this.strip, this.stage)
  private readonly explorer = new DbExplorer({ open: (s, t, keep) => this.openTable(s, t, keep), query: (s, t) => this.openQuery(s, t) })
  private docs: DbDoc[] = []
  private activeKey = ''
  private queries = 0
  private connectionId = ''
  private explorerContext = ''
  private active = false
  private switching = false
  private readonly unlisten: () => void

  constructor() {
    this.newQuery.addEventListener('click', () => this.openQuery())
    this.el.append(this.body)
    this.unlisten = dbState.listen(() => { if (this.active) this.build() })
  }

  show(visible: boolean): void {
    if (visible === this.active) return
    this.active = visible
    this.docs.find((d) => d.key === this.activeKey)?.show(visible)
    if (!visible) return
    void dbState.load().then(() => { if (this.active) this.build() })
    this.build()
  }

  dispose(): void { this.unlisten(); this.explorer.dispose(); for (const doc of this.docs) doc.dispose() }

  /** Opens a query tab on the table being looked at, for the Performance page and the palette. */
  openQuery(schema = dbState.selection.schema, table = this.activeTable(), database = dbState.database): void {
    const connection = dbState.current
    if (!connection || connection.engine === 'mongodb') return
    const context = connection.engine === 'sqlserver' ? database : connection.database
    const scopedConnection = { ...connection, database: context }
    const activeDoc = this.docs.find((doc) => doc.key === this.activeKey)
    if (activeDoc instanceof TableDoc && connection.engine === 'sqlserver' && activeDoc.connection.database !== context) table = ''
    const text = table ? previewSql(connection.engine, schema, table, QUERY_ROWS).replace(' FROM', '\nFROM').replace(' LIMIT', '\nLIMIT') + ';\n' : ''
    const doc = new QueryDoc(scopedConnection, ++this.queries, text)
    this.docs = [...this.docs, doc]
    this.activate(doc.key)
  }

  private activeTable(): string {
    const doc = this.docs.find((d) => d.key === this.activeKey)
    return doc instanceof TableDoc ? doc.table : ''
  }

  private build(): void {
    const connection = dbState.current
    this.newQuery.hidden = !connection || connection.engine === 'mongodb'
    this.askAgent.sync()
    if (!dbState.loaded) { this.body.replaceChildren(h('p', { class: 'svc-note', role: 'status' }, 'Loading connections…')); return }
    if (!connection) { this.reset(''); this.body.replaceChildren(empty(() => void addConnection('new'), () => void addConnection('discover'))); return }
    const context = connection.engine === 'sqlserver' ? dbState.database : connection.database
    if (this.connectionId !== connection.id && this.holdsEdits()) { if (!this.switching) void this.confirmSwitch(connection.name); return }
    if (this.connectionId !== connection.id) { this.reset(connection.id); this.explorerContext = context; void this.explorer.reload() }
    else if (this.explorerContext !== context) { this.explorerContext = context; void this.explorer.reload() }
    if (this.body.firstElementChild !== this.explorer.el) this.body.replaceChildren(this.explorer.el, this.main)
    this.paint()
  }

  private holdsEdits(): boolean {
    return !!this.connectionId && dbState.connections.some((c) => c.id === this.connectionId) && this.docs.some((d) => (d.pendingChanges?.() ?? 0) > 0)
  }

  /** Switching connection closes the tabs, so unsaved edits are asked about first; cancel puts the old connection back. */
  private async confirmSwitch(next: string): Promise<void> {
    const previous = this.connectionId
    const dirty = this.docs.filter((d) => (d.pendingChanges?.() ?? 0) > 0)
    const count = dirty.reduce((sum, d) => sum + (d.pendingChanges?.() ?? 0), 0)
    const what = `${count} unsaved ${count === 1 ? 'change' : 'changes'}`
    const where = dirty.length === 1 ? `the ${dirty[0].title} tab` : `${dirty.length} tabs (${dirty.map((d) => d.title).join(', ')})`
    this.switching = true
    const ok = await confirmDialog({
      title: `Switch to ${next} and discard ${what}?`,
      body: `${where} ${dirty.length === 1 ? 'has' : 'have'} ${what} that will be lost when its tabs close.`,
      confirmLabel: `Discard ${what}`
    })
    this.switching = false
    if (ok) { this.reset(''); this.build() } else dbState.select(previous)
  }

  /** Tabs belong to one connection: switching connection closes them. */
  private reset(id: string): void {
    for (const doc of this.docs) doc.dispose()
    this.docs = []
    this.activeKey = ''
    this.queries = 0
    this.connectionId = id
  }

  private openTable(schema: string, table: string, keep: boolean): void {
    const connection = dbState.current
    if (!connection) return
    dbState.selection = { schema, table }
    const scopedConnection = { ...connection, database: connection.engine === 'sqlserver' ? dbState.database : connection.database }
    const key = `table\0${scopedConnection.database}\0${schema}\0${table}`
    const found = this.docs.find((d) => d.key === key)
    if (found) { found.keep ||= keep; this.activate(key); return }
    const doc = new TableDoc(scopedConnection, schema, table, () => this.openQuery(schema, table, scopedConnection.database))
    doc.keep = keep
    doc.el.addEventListener('input', () => { doc.keep = true; this.paint() })
    doc.el.addEventListener('click', (event) => { if ((event.target as HTMLElement).closest('.svc-grid-sort')) { doc.keep = true; this.paint() } })
    const preview = this.docs.findIndex((d) => d.kind === 'table' && !d.keep)
    if (preview >= 0) { this.docs[preview].dispose(); this.docs = this.docs.map((d, i) => (i === preview ? doc : d)) }
    else this.docs = [...this.docs, doc]
    this.activate(key)
  }

  private activate(key: string): void {
    if (this.activeKey !== key) this.docs.find((d) => d.key === this.activeKey)?.show(false)
    this.activeKey = key
    const doc = this.docs.find((d) => d.key === key)
    doc?.show(true)
    this.explorer.setActive(doc instanceof TableDoc ? doc.schema : '', doc instanceof TableDoc ? doc.table : '')
    this.paint()
  }

  private async close(key: string): Promise<void> {
    const found = this.docs.find((d) => d.key === key)
    if (!found) return
    if (found.confirmClose && !(await found.confirmClose())) return
    const index = this.docs.findIndex((d) => d.key === key)
    if (index < 0) return
    this.docs[index].dispose()
    this.docs = this.docs.filter((d) => d.key !== key)
    if (this.activeKey === key) this.activate(this.docs[Math.min(index, this.docs.length - 1)]?.key ?? '')
    else this.paint()
  }

  private paint(): void {
    this.askAgent.sync()
    this.strip.replaceChildren(...this.docs.map((doc) => {
      const selected = doc.key === this.activeKey
      const tab = h('div', {
        class: `files-tab db-tab${selected ? ' active' : ''}${doc.keep ? '' : ' preview'}`, role: 'tab', tabindex: selected ? 0 : -1, 'aria-selected': String(selected), title: doc.title
      }, icon(doc.kind === 'table' ? SERVICE_ICONS.table : ICONS.terminal), h('span', { class: 'files-tab-name' }, doc.title),
      h('button', { type: 'button', class: 'files-tab-close', 'aria-label': `Close ${doc.title}`, title: `Close ${doc.title}`, onClick: (event: Event) => { event.stopPropagation(); void this.close(doc.key) } }, icon(ICONS.closeSmall)))
      tab.addEventListener('click', () => this.activate(doc.key))
      tab.addEventListener('dblclick', () => { doc.keep = true; this.paint() })
      tab.addEventListener('auxclick', (event) => { if (event.button === 1) void this.close(doc.key) })
      return tab
    }))
    this.strip.hidden = !this.docs.length
    const doc = this.docs.find((d) => d.key === this.activeKey)
    if (doc) { if (this.stage.firstElementChild !== doc.el) this.stage.replaceChildren(doc.el); return }
    const sql = dbState.current?.engine !== 'mongodb'
    this.stage.replaceChildren(h('div', { class: 'db-start' },
      h('h3', {}, dbState.current?.name ?? ''),
      h('p', { class: 'db-start-meta' }, connectionSummary()),
      h('p', {}, sql ? 'Pick a table on the left to see its rows, or write a query.' : 'Pick a collection on the left to see its documents.'),
      sql ? h('button', { type: 'button', class: 'btn primary small', onClick: () => this.openQuery() }, icon(ICONS.terminal), 'New query') : null))
  }
}
