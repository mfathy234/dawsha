import { kindOf, KEY_KINDS, type EditColumn, type EditInfo } from '../../shared/dbEdit'
import type { SqlEngine } from '../../shared/dbEditSql'
import type { Rows } from './types'

export interface RawColumn { name: string; type: string; nullable: boolean; hasDefault: boolean; auto: boolean; readOnly: boolean }
export interface RawKey { index: string; primary: boolean; column: string }

const yes = (value: unknown): boolean => value === true || value === 1 || value === '1' || value === 't' || /^(?:yes|y|true)$/i.test(String(value))

/** Puts the catalog rows of any engine into one EditInfo: the columns with their kinds and the key that identifies a row. */
export function buildInfo(engine: SqlEngine, schema: string, table: string, isTable: boolean, raw: RawColumn[], keys: RawKey[]): EditInfo {
  const columns: EditColumn[] = raw.map((c) => ({ ...c, kind: kindOf(engine, c.type) }))
  if (!isTable) return { schema, table, columns, key: [], reason: `${table} is a view, so its rows cannot be changed here.` }
  const groups = new Map<string, RawKey[]>()
  for (const key of keys) groups.set(key.index, [...(groups.get(key.index) ?? []), key])
  const ordered = [...groups.values()].sort((a, b) => Number(b[0].primary) - Number(a[0].primary))
  for (const group of ordered) {
    const members = group.map((k) => columns.find((c) => c.name === k.column))
    if (members.some((c) => !c || !KEY_KINDS.has(c.kind) || (!group[0].primary && c.nullable))) continue
    return { schema, table, columns, key: group.map((k) => k.column) }
  }
  return { schema, table, columns, key: [], reason: `${table} has no primary key or unique key Dawsha can use, so it cannot tell which row a change belongs to.` }
}

const sized = (type: string, length: unknown, precision: unknown, scale: unknown): string => {
  const t = type.toLowerCase()
  if (/char|text|binary/.test(t) && length !== null && length !== undefined && Number(length) !== -1) return `${type}(${Number(length)})`
  if (/char|text|binary/.test(t) && Number(length) === -1) return `${type}(max)`
  if (/^(?:numeric|decimal)$/.test(t) && precision !== null && precision !== undefined) return `${type}(${Number(precision)},${Number(scale ?? 0)})`
  return type
}

export async function readPostgres(rows: Rows, schema: string, table: string): Promise<EditInfo> {
  const kind = await rows("SELECT c.relkind FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relname = $2", [schema, table])
  const columns = await rows(
    `SELECT column_name, data_type, is_nullable, character_maximum_length, numeric_precision, numeric_scale, column_default IS NOT NULL, is_identity, identity_generation, is_generated
     FROM information_schema.columns WHERE table_schema = $1 AND table_name = $2 ORDER BY ordinal_position`, [schema, table])
  const keys = await rows(
    `SELECT i.relname, ix.indisprimary, a.attname FROM pg_index ix JOIN pg_class t ON t.oid = ix.indrelid JOIN pg_namespace n ON n.oid = t.relnamespace
     JOIN pg_class i ON i.oid = ix.indexrelid CROSS JOIN LATERAL unnest(ix.indkey::int2[]) WITH ORDINALITY AS k(attnum, ord)
     JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = k.attnum
     WHERE n.nspname = $1 AND t.relname = $2 AND ix.indisunique AND ix.indisvalid AND ix.indpred IS NULL AND ix.indexprs IS NULL AND k.attnum > 0
     ORDER BY ix.indisprimary DESC, i.relname, k.ord`, [schema, table])
  const raw = columns.map((r): RawColumn => ({
    name: String(r[0]), type: sized(String(r[1]), r[3], r[4], r[5]), nullable: yes(r[2]),
    hasDefault: yes(r[6]) || yes(r[7]), auto: yes(r[7]) || /^nextval\(/.test(String(r[6] ?? '')), readOnly: String(r[8]) === 'ALWAYS' || String(r[9]) === 'ALWAYS'
  }))
  return buildInfo('postgres', schema, table, ['r', 'p'].includes(String(kind[0]?.[0])), raw, keys.map((k) => ({ index: String(k[0]), primary: yes(k[1]), column: String(k[2]) })))
}

export async function readMysql(rows: Rows, schema: string, table: string): Promise<EditInfo> {
  const kind = await rows('SELECT table_type FROM information_schema.tables WHERE table_schema = ? AND table_name = ?', [schema, table])
  const columns = await rows(
    `SELECT column_name, column_type, is_nullable, column_default IS NOT NULL, extra FROM information_schema.columns
     WHERE table_schema = ? AND table_name = ? ORDER BY ordinal_position`, [schema, table])
  const keys = await rows(
    `SELECT index_name, column_name, sub_part FROM information_schema.statistics WHERE table_schema = ? AND table_name = ? AND non_unique = 0
     ORDER BY index_name = 'PRIMARY' DESC, index_name, seq_in_index`, [schema, table])
  const raw = columns.map((r): RawColumn => ({
    name: String(r[0]), type: String(r[1]), nullable: yes(r[2]), hasDefault: yes(r[3]) || /auto_increment/i.test(String(r[4])),
    auto: /auto_increment/i.test(String(r[4])), readOnly: /\b(?:VIRTUAL|STORED) GENERATED\b/i.test(String(r[4]))
  }))
  const prefixed = new Set(keys.filter((k) => k[2] !== null && k[2] !== undefined).map((k) => String(k[0])))
  const usable = keys.filter((k) => !prefixed.has(String(k[0]))).map((k) => ({ index: String(k[0]), primary: String(k[0]) === 'PRIMARY', column: String(k[1]) }))
  return buildInfo('mysql', schema, table, String(kind[0]?.[0]).toUpperCase() === 'BASE TABLE', raw, usable)
}

const OBJECT = 'OBJECT_ID(QUOTENAME(@p1) + N\'.\' + QUOTENAME(@p2))'

export async function readSqlServer(rows: Rows, schema: string, table: string): Promise<EditInfo> {
  const kind = await rows(`SELECT type FROM sys.objects WHERE object_id = ${OBJECT}`, [schema, table])
  const columns = await rows(
    `SELECT c.name, ISNULL(ty.name, N'clr'), c.is_nullable, CASE WHEN ty.name IN (N'nvarchar', N'nchar') AND c.max_length > 0 THEN c.max_length / 2 ELSE c.max_length END, c.precision, c.scale,
       CASE WHEN c.default_object_id <> 0 THEN 1 ELSE 0 END, c.is_identity, CASE WHEN c.is_computed = 1 OR ty.name IN (N'timestamp', N'rowversion') THEN 1 ELSE 0 END
     FROM sys.columns c LEFT JOIN sys.types ty ON ty.system_type_id = c.system_type_id AND ty.user_type_id = ty.system_type_id WHERE c.object_id = ${OBJECT} ORDER BY c.column_id`, [schema, table])
  const keys = await rows(
    `SELECT i.name, i.is_primary_key, col.name FROM sys.indexes i
     JOIN sys.index_columns ic ON ic.object_id = i.object_id AND ic.index_id = i.index_id
     JOIN sys.columns col ON col.object_id = ic.object_id AND col.column_id = ic.column_id
     WHERE i.object_id = ${OBJECT} AND i.is_unique = 1 AND i.has_filter = 0 AND ic.is_included_column = 0 AND ic.key_ordinal > 0
     ORDER BY i.is_primary_key DESC, i.name, ic.key_ordinal`, [schema, table])
  const raw = columns.map((r): RawColumn => ({
    name: String(r[0]), type: sized(String(r[1]), /char|binary/i.test(String(r[1])) ? r[3] : null, r[4], r[5]), nullable: yes(r[2]),
    hasDefault: yes(r[6]) || yes(r[7]), auto: yes(r[7]), readOnly: yes(r[7]) || yes(r[8])
  }))
  return buildInfo('sqlserver', schema, table, String(kind[0]?.[0]).trim() === 'U', raw, keys.map((k) => ({ index: String(k[0]), primary: yes(k[1]), column: String(k[2]) })))
}

/** SQLite's catalog is read with its own pragmas by the client; this maps the rows the pragmas return. */
export function sqliteInfo(table: string, isTable: boolean, columns: { name: string; type: string; nn: number; dflt: unknown; pk: number; hidden: number }[], indexes: { name: string; columns: string[] }[]): EditInfo {
  const primaries = columns.filter((c) => c.pk > 0).sort((a, b) => a.pk - b.pk)
  const rowid = primaries.length === 1 && /^integer$/i.test(primaries[0].type.trim())
  const raw = columns.filter((c) => c.hidden !== 1).map((c): RawColumn => ({
    name: c.name, type: c.type, nullable: !c.nn && !(rowid && c.pk > 0), hasDefault: c.dflt !== null && c.dflt !== undefined || (rowid && c.pk > 0),
    auto: rowid && c.pk > 0, readOnly: c.hidden === 2 || c.hidden === 3
  }))
  const keys: RawKey[] = [
    ...primaries.map((c) => ({ index: '\0primary', primary: true, column: c.name })),
    ...indexes.flatMap((ix) => ix.columns.map((column) => ({ index: ix.name, primary: false, column })))
  ]
  return buildInfo('sqlite', 'main', table, isTable, raw, keys)
}
