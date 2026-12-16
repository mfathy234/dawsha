import type { DbCell, DbEngine } from './dbConnections'

/** Editing result rows in place: column kinds, cell parsing and the change shapes main accepts. Pure, so main and the grid share it. */

export type EditKind = 'int' | 'decimal' | 'float' | 'bool' | 'date' | 'datetime' | 'time' | 'text' | 'json' | 'uuid' | 'other'

export interface EditColumn {
  name: string
  /** The type as the server spells it, with its length or precision, like nvarchar(120) or decimal(10,2). */
  type: string
  kind: EditKind
  nullable: boolean
  /** Computed, identity-always or rowversion: the server refuses any value written to it. */
  readOnly: boolean
  /** The server fills it in when no value is given: identity, serial, auto increment. */
  auto: boolean
  hasDefault: boolean
}

export interface EditInfo {
  schema: string
  table: string
  columns: EditColumn[]
  /** The primary key, or a unique key whose columns are all NOT NULL; empty when none exists. */
  key: string[]
  /** Why editing is off, when it is. */
  reason?: string
}

export type DbChange =
  | { kind: 'update'; key: Record<string, DbCell>; set: Record<string, DbCell> }
  | { kind: 'insert'; values: Record<string, DbCell> }
  | { kind: 'delete'; key: Record<string, DbCell> }

export interface ApplyResult { applied: number; failed?: { index: number; error: string } }

export type ApplyOutcome = ({ ok: true; applied: number } | { ok: false; error: string; failedIndex?: number; code?: 'read-only' | 'confirm' })

export const MAX_CHANGES = 500
export const MAX_EDIT_TEXT = 1_000_000

export class EditError extends Error {
  constructor(message: string, readonly index = -1) { super(message) }
}

export interface ParsedType { name: string; length?: number; precision?: number; scale?: number; unsigned: boolean }

export function parseType(type: string): ParsedType {
  let text = type.trim().toLowerCase().replace(/\s+/g, ' ')
  const unsigned = /\bunsigned\b/.test(text)
  text = text.replace(/\b(?:unsigned|zerofill)\b/g, '').replace(/\s+/g, ' ').trim()
  let zone = ''
  const found = / (with|without) time zone$/.exec(text)
  if (found) { text = text.slice(0, found.index); zone = found[1] === 'with' ? '_with_tz' : '_without_tz' }
  const args = /\(\s*(\d+|max)\s*(?:,\s*(\d+)\s*)?\)/.exec(text)
  const first = args && args[1] !== 'max' ? Number(args[1]) : undefined
  return { name: text.replace(/\(.*$/, '').trim() + zone, length: first, precision: first, scale: args?.[2] ? Number(args[2]) : undefined, unsigned }
}

const INT = new Set(['tinyint', 'smallint', 'int', 'integer', 'bigint', 'mediumint', 'serial', 'bigserial', 'smallserial', 'int2', 'int4', 'int8', 'year'])
const FLOAT = new Set(['float', 'double', 'real', 'double precision', 'float4', 'float8'])
const DECIMAL = new Set(['decimal', 'numeric', 'money', 'smallmoney', 'dec', 'number'])
const TEXT = new Set(['char', 'varchar', 'nchar', 'nvarchar', 'text', 'ntext', 'tinytext', 'mediumtext', 'longtext', 'character varying', 'character', 'citext',
  'string', 'clob', 'enum', 'set', 'xml', 'name', 'bpchar', 'varchar2', 'nvarchar2', 'native character', 'varying character', 'nchar varying'])
const DATETIME = new Set(['datetime', 'datetime2', 'smalldatetime', 'timestamp', 'timestamptz', 'datetimeoffset', 'timestamp_without_tz', 'timestamp_with_tz'])

/** Classifies a column type of any supported engine; anything it cannot write safely is `other`. */
export function kindOf(engine: DbEngine, type: string): EditKind {
  const t = parseType(type)
  const { name } = t
  if (name === 'tinyint' && t.length === 1 && engine === 'mysql') return 'bool'
  if (name === 'bool' || name === 'boolean' || (name === 'bit' && engine === 'sqlserver')) return 'bool'
  if (INT.has(name)) return 'int'
  if (FLOAT.has(name)) return 'float'
  if (DECIMAL.has(name)) return 'decimal'
  if (name === 'date') return 'date'
  if (name === 'time' || name === 'timetz' || name === 'time_without_tz' || name === 'time_with_tz') return 'time'
  if (name === 'timestamp' && engine === 'sqlserver') return 'other'
  if (DATETIME.has(name)) return 'datetime'
  if (name === 'json' || name === 'jsonb') return 'json'
  if (name === 'uuid' || name === 'uniqueidentifier') return 'uuid'
  if (TEXT.has(name) || (engine === 'sqlite' && name === '')) return 'text'
  if (engine === 'sqlite' && /int/.test(name)) return 'int'
  if (engine === 'sqlite' && /char|clob|text/.test(name)) return 'text'
  if (engine === 'sqlite' && /real|floa|doub/.test(name)) return 'float'
  if (engine === 'sqlite' && /date|time/.test(name)) return 'datetime'
  return 'other'
}

const INT_RANGES: Record<string, [bigint, bigint]> = {
  tinyint: [-128n, 127n], smallint: [-32768n, 32767n], int2: [-32768n, 32767n], mediumint: [-8388608n, 8388607n], int: [-2147483648n, 2147483647n], integer: [-2147483648n, 2147483647n],
  int4: [-2147483648n, 2147483647n], serial: [1n, 2147483647n], smallserial: [1n, 32767n], bigserial: [1n, 9223372036854775807n], year: [1901n, 2155n]
}
const BIG: [bigint, bigint] = [-9223372036854775808n, 9223372036854775807n]

function intRange(engine: DbEngine, type: ParsedType): [bigint, bigint] {
  if (engine === 'sqlserver' && type.name === 'tinyint') return [0n, 255n]
  if (engine === 'sqlite') return BIG
  const base = INT_RANGES[type.name] ?? BIG
  if (!type.unsigned) return base
  const span = base[1] - base[0] + 1n
  return [0n, span - 1n]
}

export type Parsed = { ok: true; value: DbCell } | { ok: false; error: string }
const fail = (error: string): Parsed => ({ ok: false, error })
const good = (value: DbCell): Parsed => ({ ok: true, value })

const DATE = /^(\d{4})-(\d{2})-(\d{2})$/
const TIME = /^(\d{2}):(\d{2})(?::(\d{2})(\.\d{1,7})?)?$/
const STAMP = /^(\d{4}-\d{2}-\d{2})[T ](\d{2}:\d{2}(?::\d{2}(?:\.\d{1,7})?)?)\s*(Z|[+-]\d{2}:?\d{2})?$/i

function realDate(text: string): boolean {
  const m = DATE.exec(text)
  if (!m) return false
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])]
  const date = new Date(Date.UTC(y, mo - 1, d))
  return date.getUTCFullYear() === y && date.getUTCMonth() === mo - 1 && date.getUTCDate() === d
}

const clockOk = (text: string): boolean => {
  const m = TIME.exec(text)
  return !!m && Number(m[1]) < 24 && Number(m[2]) < 60 && Number(m[3] ?? 0) < 60
}

const withSeconds = (clock: string): string => (/^\d{2}:\d{2}$/.test(clock) ? `${clock}:00` : clock)

function parseInteger(engine: DbEngine, column: EditColumn, text: string): Parsed {
  if (!/^[+-]?\d+$/.test(text)) return fail(`${column.name} is a ${column.type} column and takes a whole number. You typed "${text}".`)
  const big = BigInt(text)
  const [low, high] = intRange(engine, parseType(column.type))
  if (big < low || big > high) return fail(`${column.name} holds whole numbers from ${low} to ${high}. You typed ${text}.`)
  const number = Number(big)
  return good(Number.isSafeInteger(number) ? number : big.toString())
}

function parseDecimal(column: EditColumn, text: string): Parsed {
  const t = parseType(column.type)
  const m = /^([+-]?)(\d+)(?:\.(\d+))?$/.exec(text)
  if (!m) return fail(`${column.name} takes a number like 12500.50. You typed "${text}".`)
  const [, sign, whole, fraction = ''] = m
  const hasLimit = t.precision !== undefined && t.name !== 'money' && t.name !== 'smallmoney'
  const scale = t.scale ?? 0
  if (hasLimit) {
    const room = (t.precision ?? 0) - scale
    const digits = whole.replace(/^0+(?=\d)/, '')
    if (digits.length > room && digits !== '0') return fail(`${column.name} is ${column.type}: up to ${room} digits before the point${scale ? ` and ${scale} after it` : ''}. You typed "${text}".`)
    if (fraction.length > scale) return fail(`${column.name} is ${column.type}: up to ${scale} decimal${scale === 1 ? '' : 's'}. You typed "${text}".`)
  }
  return good(`${sign === '-' ? '-' : ''}${whole}${fraction ? '.' + fraction : ''}`)
}

function parseBool(column: EditColumn, text: string): Parsed {
  if (/^(1|true|yes|t|y)$/i.test(text)) return good(true)
  if (/^(0|false|no|f|n)$/i.test(text)) return good(false)
  return fail(`${column.name} is a ${/bit/i.test(column.type) ? 'bit' : 'yes or no'} column. Use 1 or 0.`)
}

function parseTemporal(column: EditColumn, text: string): Parsed {
  const aware = /offset|tz|with time zone/i.test(column.type)
  if (column.kind === 'date') return realDate(text) ? good(text) : fail(`${column.name} expects a date like 2026-12-16.`)
  if (column.kind === 'time') return clockOk(text) ? good(withSeconds(text)) : fail(`${column.name} expects a time like 09:30:00.`)
  const m = STAMP.exec(text) ?? (realDate(text) ? [text, text, '00:00:00', undefined] : null)
  if (!m || !realDate(m[1]) || !clockOk(m[2].length === 5 ? `${m[2]}:00` : m[2])) return fail(`${column.name} expects a date and time like 2026-12-16 09:30:00.`)
  const zone = m[3]
  if (zone && !/^z$/i.test(zone) && !aware) return fail(`${column.name} is ${column.type}, which has no time zone. Remove the ${zone}.`)
  const stamp = `${m[1]} ${withSeconds(m[2])}`
  return good(zone && aware ? `${stamp}${/^z$/i.test(zone) ? '+00:00' : zone.includes(':') ? zone : `${zone.slice(0, 3)}:${zone.slice(3)}`}` : stamp)
}

function parseText(engine: DbEngine, column: EditColumn, text: string): Parsed {
  const type = parseType(column.type)
  if (engine !== 'sqlite' && type.length !== undefined && /char|text|string|clob|name/.test(type.name) && text.length > type.length) {
    return fail(`${column.name} holds at most ${type.length} characters. You typed ${text.length}.`)
  }
  return good(text)
}

/** Turns what was typed into the value that will be written, or says exactly what is wrong. Empty means NULL for anything but text. */
export function parseCell(engine: DbEngine, column: EditColumn, input: string): Parsed {
  if (column.kind === 'other') return fail(`${column.name} is a ${column.type || 'binary'} column, which cannot be edited here.`)
  if (column.readOnly) return fail(`${column.name} is generated by the database and cannot be changed.`)
  if (input.length > MAX_EDIT_TEXT) return fail(`${column.name} is too long to save from here.`)
  const text = column.kind === 'text' || column.kind === 'json' ? input : input.trim()
  if (!text && column.kind !== 'text') {
    return column.nullable ? good(null) : fail(`${column.name} cannot be empty. The column is NOT NULL.`)
  }
  switch (column.kind) {
    case 'int': return parseInteger(engine, column, text)
    case 'decimal': return parseDecimal(column, text)
    case 'float': return Number.isFinite(Number(text)) && /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(text) ? good(Number(text)) : fail(`${column.name} takes a number. You typed "${text}".`)
    case 'bool': return parseBool(column, text)
    case 'date': case 'datetime': case 'time': return parseTemporal(column, text)
    case 'uuid': return /^\{?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\}?$/i.test(text) ? good(text.replace(/[{}]/g, '')) : fail(`${column.name} expects a UUID like 123e4567-e89b-12d3-a456-426614174000.`)
    case 'json': try { JSON.parse(text); return good(text) } catch { return fail(`${column.name} must be valid JSON.`) }
    default: return parseText(engine, column, text)
  }
}

/** Checks a value that arrived typed, as main must: it is run through the same parser, so main never trusts the grid. */
export function checkValue(engine: DbEngine, column: EditColumn, value: unknown): Parsed {
  if (value === null) return column.nullable && !column.readOnly ? good(null) : fail(`${column.name} cannot be NULL.`)
  if (column.kind === 'other') return fail(`${column.name} cannot be edited here.`)
  if (typeof value === 'boolean') {
    if (column.kind !== 'bool') return fail(`${column.name} has a value of the wrong kind.`)
    return column.readOnly ? fail(`${column.name} is generated by the database and cannot be changed.`) : good(value)
  }
  if (typeof value === 'string' || typeof value === 'number') return parseCell(engine, column, String(value))
  return fail(`${column.name} has a value of the wrong kind.`)
}

/** Kinds that identify a row safely: equality on them is exact, so a key is never built from a float or a time. */
export const KEY_KINDS: ReadonlySet<EditKind> = new Set<EditKind>(['int', 'text', 'uuid', 'decimal', 'bool'])

const SAFE_NAME = (value: unknown): value is string => typeof value === 'string' && value.length > 0 && value.length <= 256 && !value.includes('\0')
const SAFE_CELL = (value: unknown): value is DbCell =>
  value === null || typeof value === 'boolean' || (typeof value === 'number' && Number.isFinite(value)) || (typeof value === 'string' && value.length <= MAX_EDIT_TEXT)

function record(value: unknown): Record<string, DbCell> | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null
  const out: Record<string, DbCell> = {}
  const entries = Object.entries(value as Record<string, unknown>)
  if (entries.length > 256) return null
  for (const [name, cell] of entries) {
    if (!SAFE_NAME(name) || !SAFE_CELL(cell)) return null
    out[name] = cell
  }
  return out
}

/** The shape check main does on whatever the renderer sends, before anything reaches a driver. Null means "not a valid list of changes". */
export function sanitizeChanges(raw: unknown): DbChange[] | null {
  if (!Array.isArray(raw) || !raw.length || raw.length > MAX_CHANGES) return null
  const out: DbChange[] = []
  for (const item of raw as unknown[]) {
    const change = item as { kind?: unknown; key?: unknown; set?: unknown; values?: unknown } | null
    if (!change || typeof change !== 'object') return null
    if (change.kind === 'update') {
      const key = record(change.key); const set = record(change.set)
      if (!key || !set || !Object.keys(set).length) return null
      out.push({ kind: 'update', key, set })
    } else if (change.kind === 'insert') {
      const values = record(change.values)
      if (!values) return null
      out.push({ kind: 'insert', values })
    } else if (change.kind === 'delete') {
      const key = record(change.key)
      if (!key) return null
      out.push({ kind: 'delete', key })
    } else return null
  }
  return out
}

export const isSafeName = SAFE_NAME
