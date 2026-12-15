import { MAX_NODE_ITEMS, type DbColumn, type DbQueryResult, type ResolvedConnection } from '../../shared/dbConnections'
import { finishResult } from '../../shared/dbPayload'
import { CONNECT_TIMEOUT_MS, exportsOf, type DbClient, type RunOptions } from './types'

const SYSTEM = new Set(['admin', 'local', 'config'])

/** BSON values (ObjectId, Decimal128, Long, Binary) become plain text or numbers before they leave the driver. */
function plain(value: unknown): unknown {
  if (value && typeof value === 'object' && '_bsontype' in value) {
    const kind = String((value as { _bsontype: unknown })._bsontype)
    return kind === 'Binary' ? new Uint8Array((value as unknown as { length(): number }).length()) : String(value)
  }
  return value
}

export function mongoUri(conn: ResolvedConnection): string {
  if (conn.connectionString) return conn.connectionString
  const auth = conn.user ? `${encodeURIComponent(conn.user)}:${encodeURIComponent(conn.password)}@` : ''
  return `mongodb://${auth}${conn.host.includes(':') ? `[${conn.host}]` : conn.host}:${conn.port}/${encodeURIComponent(conn.database)}`
}

/** MongoDB through `mongodb`. Collections stand in for tables; documents become rows over the union of their top-level fields. */
export async function openMongo(conn: ResolvedConnection, timeoutMs: number): Promise<DbClient> {
  const { MongoClient } = exportsOf(await import('mongodb'))
  const client = new MongoClient(mongoUri(conn), {
    serverSelectionTimeoutMS: CONNECT_TIMEOUT_MS, connectTimeoutMS: CONNECT_TIMEOUT_MS, socketTimeoutMS: timeoutMs + 5000,
    tls: conn.ssl || undefined, appName: 'Dawsha'
  })
  await client.connect()
  await client.db(conn.database || 'admin').command({ ping: 1 })

  async function find(schema: string, collection: string, limit: number, options: RunOptions): Promise<DbQueryResult> {
    const started = performance.now()
    const docs = await client.db(schema).collection(collection).find({}, { maxTimeMS: options.timeoutMs }).limit(limit + 1).toArray()
    const columns: string[] = []
    for (const doc of docs.slice(0, limit)) for (const key of Object.keys(doc)) if (!columns.includes(key) && columns.length < 200) columns.push(key)
    const rows = docs.map((doc) => columns.map((key) => plain((doc as Record<string, unknown>)[key])))
    return finishResult({ columns, rows, ms: performance.now() - started, maxRows: limit })
  }

  return {
    async schemas() {
      if (conn.database) return [conn.database]
      const { databases } = await client.db().admin().listDatabases({ nameOnly: true })
      return databases.map((db) => db.name).filter((name) => !SYSTEM.has(name)).sort()
    },
    async tables(schema, filter) {
      const all = await client.db(schema).listCollections({}, { nameOnly: true }).toArray()
      const wanted = all.map((c) => c.name).filter((name) => name.toLowerCase().includes(filter.toLowerCase())).sort()
      return { tables: wanted.slice(0, MAX_NODE_ITEMS).map((name) => ({ name, kind: 'collection' as const })), more: wanted.length > MAX_NODE_ITEMS }
    },
    async columns(schema, table): Promise<DbColumn[]> {
      const doc = await client.db(schema).collection(table).findOne({})
      return Object.entries(doc ?? {}).slice(0, 200).map(([name, value]) => ({
        name, type: value === null ? 'null' : Array.isArray(value) ? 'array' : typeof plain(value) === 'object' ? 'object' : typeof plain(value), nullable: true, primary: name === '_id'
      }))
    },
    async query() { throw new Error('MongoDB connections use the collection browser; SQL does not apply.') },
    preview: (schema, table, rows, options) => find(schema, table, rows, options),
    close: () => client.close()
  }
}

