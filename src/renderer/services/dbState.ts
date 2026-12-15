import type { DbColumn, DbConnectionInfo, DbTableList } from '../../shared/dbConnections'
import { api } from '../api'

interface Cache { schemas?: string[]; tables: Map<string, DbTableList>; columns: Map<string, DbColumn[]> }

/**
 * The renderer's view of saved connections: the list, which one is current, and one explorer level cache per
 * connection. A level loads when it is expanded and stays until the connection changes or Refresh is pressed.
 */
class DbState {
  connections: DbConnectionInfo[] = []
  currentId = ''
  loaded = false
  /** The table the explorer and the SQL runner share; cleared when the connection changes. */
  selection: { schema: string; table: string } = { schema: '', table: '' }
  private readonly caches = new Map<string, Cache>()
  private readonly listeners = new Set<() => void>()

  listen(paint: () => void): () => void {
    this.listeners.add(paint)
    return () => this.listeners.delete(paint)
  }

  private emit(): void { for (const paint of this.listeners) paint() }

  get current(): DbConnectionInfo | undefined { return this.connections.find((c) => c.id === this.currentId) }

  async load(force = false): Promise<void> {
    if (this.loaded && !force) return
    this.connections = await api.db.list().catch(() => [])
    this.loaded = true
    if (!this.current) this.currentId = this.connections[0]?.id ?? ''
    this.emit()
  }

  select(id: string): void {
    if (id === this.currentId) return
    this.currentId = id
    this.selection = { schema: '', table: '' }
    this.emit()
  }

  added(info: DbConnectionInfo): void {
    this.connections = [...this.connections.filter((c) => c.id !== info.id), info]
    this.caches.delete(info.id)
    this.currentId = info.id
    this.selection = { schema: '', table: '' }
    this.emit()
  }

  async remove(id: string): Promise<void> {
    if (!(await api.db.remove(id))) return
    this.connections = this.connections.filter((c) => c.id !== id)
    this.caches.delete(id)
    if (this.currentId === id) { this.currentId = this.connections[0]?.id ?? ''; this.selection = { schema: '', table: '' } }
    this.emit()
  }

  private cache(id: string): Cache {
    let cache = this.caches.get(id)
    if (!cache) { cache = { tables: new Map(), columns: new Map() }; this.caches.set(id, cache) }
    return cache
  }

  refresh(): void {
    if (this.currentId) this.caches.delete(this.currentId)
    this.emit()
  }

  async schemas(id: string): Promise<{ schemas: string[] } | { error: string }> {
    const cache = this.cache(id)
    if (cache.schemas) return { schemas: cache.schemas }
    const out = await api.db.schemas(id)
    if (!out.ok) return { error: out.error }
    cache.schemas = out.schemas
    return { schemas: out.schemas }
  }

  async tables(id: string, schema: string, filter: string): Promise<{ list: DbTableList } | { error: string }> {
    const cache = this.cache(id)
    const key = `${schema}\0${filter}`
    const hit = cache.tables.get(key)
    if (hit) return { list: hit }
    const out = await api.db.tables(id, schema, filter)
    if (!out.ok) return { error: out.error }
    cache.tables.set(key, out.list)
    return { list: out.list }
  }

  async columns(id: string, schema: string, table: string): Promise<{ columns: DbColumn[] } | { error: string }> {
    const cache = this.cache(id)
    const key = `${schema}\0${table}`
    const hit = cache.columns.get(key)
    if (hit) return { columns: hit }
    const out = await api.db.columns(id, schema, table)
    if (!out.ok) return { error: out.error }
    cache.columns.set(key, out.columns)
    return { columns: out.columns }
  }
}

export const dbState = new DbState()
