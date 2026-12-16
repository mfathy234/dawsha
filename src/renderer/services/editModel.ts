import { MAX_CELL_CHARS, type DbCell, type DbConnectionInfo, type DbOrigin } from '../../shared/dbConnections'
import { parseCell, type DbChange, type EditColumn, type EditInfo } from '../../shared/dbEdit'
import { buildStatements, previewStatement, type SqlEngine } from '../../shared/dbEditSql'
import { cellText } from './gridData'

export type Row = DbCell[]

export interface EditPlan { editable: true; info: EditInfo; map: (string | null)[]; keyAt: number[] }
export interface EditOff { editable: false; reason: string }

const same = (kind: EditColumn['kind'], a: DbCell, b: DbCell): boolean => {
  if (a === b) return true
  if (a === null || b === null) return false
  if (kind === 'bool') return (a === true || a === 1 || a === '1') === (b === true || b === 1 || b === '1')
  if (kind === 'decimal' || kind === 'float' || kind === 'int') return Number(a) === Number(b)
  return String(a) === String(b)
}

/** A cell the server sent only in part (capped text, cut JSON) must never be written back or used as a key. */
export const isCut = (cell: DbCell): boolean => typeof cell === 'string' && (cell.length > MAX_CELL_CHARS || (cell.length === 2001 && cell.endsWith('…')))

export const NO_ORIGIN_SQLSERVER = 'SQL Server does not tell Dawsha which table a result column came from, so it cannot tell which row a line belongs to. Open the table itself to edit it.'
export const NO_ORIGIN = 'This result is not the rows of one table, one for one: it joins tables, groups, repeats or computes rows, or it is not a plain SELECT. Open the table itself to edit it.'

/** Decides whether a result can be edited, from what the server says about the table the result came from. */
export function planEditing(connection: DbConnectionInfo, columns: readonly string[], origin: DbOrigin | undefined, info: EditInfo | null): EditPlan | EditOff {
  if (connection.engine === 'mongodb') return { editable: false, reason: 'MongoDB documents are read only here for now.' }
  if (connection.readOnly) return { editable: false, reason: `${connection.name} is read only. Turn off read only on the connection to edit rows.` }
  if (!origin) return { editable: false, reason: connection.engine === 'sqlserver' ? NO_ORIGIN_SQLSERVER : NO_ORIGIN }
  if (!info) return { editable: false, reason: `Dawsha could not read the structure of ${origin.table}, so it cannot edit its rows.` }
  if (!info.key.length) return { editable: false, reason: info.reason ?? `${origin.table} has no primary key or unique key.` }
  const named = origin.columns.filter((name): name is string => !!name)
  if (new Set(named).size !== named.length) return { editable: false, reason: 'A column of the table appears twice in this result, so Dawsha cannot tell which copy you mean. Select each column once.' }
  const keyAt = info.key.map((name) => origin.columns.indexOf(name))
  const missing = info.key.filter((_, i) => keyAt[i] < 0)
  if (missing.length) return { editable: false, reason: `The result leaves out ${missing.join(', ')}, the key that tells rows apart. Add ${missing.length === 1 ? 'it' : 'them'} to the SELECT, or open the table itself.` }
  return { editable: true, info, map: columns.map((_, i) => origin.columns[i] ?? null), keyAt }
}

export interface Pair { change: DbChange; row: Row }

/** The pending edits of one grid, held apart from its rows until Save. Rows are told apart by identity, so sorting never confuses them. */
export class EditModel {
  private cells = new Map<Row, Map<number, DbCell>>()
  private fresh = new Map<Row, Map<number, DbCell>>()
  private gone = new Set<Row>()
  private failed = new Map<Row, Set<number>>()

  constructor(private readonly plan: EditPlan, private readonly engine: SqlEngine, readonly table: string, private readonly width: number) {}

  get info(): EditInfo { return this.plan.info }
  columnInfo(column: number): EditColumn | undefined {
    const name = this.plan.map[column]
    return name ? this.plan.info.columns.find((c) => c.name === name) : undefined
  }
  isKey(column: number): boolean { const name = this.plan.map[column]; return !!name && this.plan.info.key.includes(name) }
  typeOf(column: number): string { return this.columnInfo(column)?.type ?? '' }

  isNew(row: Row): boolean { return this.fresh.has(row) }
  isGone(row: Row): boolean { return this.gone.has(row) }
  isChanged(row: Row, column: number): boolean { return !!this.cells.get(row)?.has(column) || !!this.fresh.get(row)?.has(column) }
  isFailed(row: Row, column: number): boolean { return !!this.failed.get(row)?.has(column) }
  get dirty(): boolean { return this.count > 0 }

  value(row: Row, column: number): DbCell {
    const given = (this.fresh.get(row) ?? this.cells.get(row))?.get(column)
    return given !== undefined ? given : row[column]
  }

  /** What an unset cell of a new row shows: the database fills it in. */
  placeholder(row: Row, column: number): 'auto' | 'default' | null {
    if (!this.fresh.has(row) || this.fresh.get(row)!.has(column)) return null
    const info = this.columnInfo(column)
    return info?.auto ? 'auto' : info?.hasDefault ? 'default' : null
  }

  /** Why a cell cannot be edited, or null when it can. */
  blocked(row: Row, column: number): string | null {
    const info = this.columnInfo(column)
    if (!info) return 'This column is computed by the query, so it has no cell of its own to change.'
    if (info.kind === 'other') return `${info.name} is a ${info.type || 'binary'} column, which cannot be edited here.`
    if (info.readOnly) return `${info.name} is generated by the database, so it is not editable.`
    if (this.gone.has(row)) return 'This row is marked for deletion. Undo that to edit it.'
    if (!this.fresh.has(row)) {
      if (isCut(row[column])) return `${info.name} is longer than Dawsha loaded, so editing it here would cut it. Edit it in a query instead.`
      if (!this.identified(row)) return 'This row has no usable key value, so a change could not be tied to it.'
    }
    return null
  }

  private identified(row: Row): boolean {
    return this.plan.keyAt.every((at) => row[at] !== null && row[at] !== undefined && !isCut(row[at]))
  }

  editText(row: Row, column: number): string {
    const v = this.value(row, column)
    return v === null || v === undefined ? '' : cellText(v)
  }

  hint(column: number): string {
    const info = this.columnInfo(column)
    return info ? `${info.type}${info.nullable ? ', nullable' : ', required'}` : ''
  }

  /** Parses typed text into a cell. Returns the error to show, or null when it was accepted. */
  commit(row: Row, column: number, text: string): string | null {
    const info = this.columnInfo(column)
    if (!info) return 'This column cannot be edited.'
    const parsed = parseCell(this.engine, info, text)
    if (!parsed.ok) return parsed.error
    this.set(row, column, info.kind === 'bool' && typeof row[column] === 'number' && typeof parsed.value === 'boolean' ? Number(parsed.value) : parsed.value)
    return null
  }

  setNull(row: Row, column: number): string | null {
    const info = this.columnInfo(column)
    if (!info || !info.nullable) return `${info?.name ?? 'This column'} cannot be NULL. The column is NOT NULL.`
    this.set(row, column, null)
    return null
  }

  private set(row: Row, column: number, value: DbCell): void {
    this.failed.delete(row)
    const fresh = this.fresh.get(row)
    if (fresh) { fresh.set(column, value); return }
    const info = this.columnInfo(column)!
    const pending = this.cells.get(row) ?? new Map<number, DbCell>()
    if (same(info.kind, value, row[column])) pending.delete(column); else pending.set(column, value)
    if (pending.size) this.cells.set(row, pending); else this.cells.delete(row)
  }

  addRow(): Row {
    const row: Row = Array.from({ length: this.width }, () => null)
    this.fresh.set(row, new Map())
    return row
  }

  removeNew(row: Row): void { this.fresh.delete(row) }
  markDelete(row: Row): void { this.gone.add(row); this.cells.delete(row); this.failed.delete(row) }
  undoDelete(row: Row): void { this.gone.delete(row) }
  clearFailures(): void { this.failed.clear() }
  discard(): Row[] { const added = [...this.fresh.keys()]; this.cells.clear(); this.fresh.clear(); this.gone.clear(); this.failed.clear(); return added }

  get count(): number { return this.cells.size + this.fresh.size + this.gone.size }
  get editedCells(): number { let n = 0; this.cells.forEach((m) => { n += m.size }); return n }
  get addedRows(): number { return this.fresh.size }
  get deletedRows(): number { return this.gone.size }

  private keyOf(row: Row): Record<string, DbCell> {
    return Object.fromEntries(this.plan.info.key.map((name, i) => [name, row[this.plan.keyAt[i]]]))
  }

  private named(values: Map<number, DbCell>): Record<string, DbCell> {
    return Object.fromEntries([...values].map(([column, value]) => [this.plan.map[column]!, value]))
  }

  /** Updates, then inserts, then deletes, each tied to the row it came from. */
  pairs(): Pair[] {
    const out: Pair[] = []
    for (const [row, values] of this.cells) out.push({ row, change: { kind: 'update', key: this.keyOf(row), set: this.named(values) } })
    for (const [row, values] of this.fresh) out.push({ row, change: { kind: 'insert', values: this.named(values) } })
    for (const row of this.gone) out.push({ row, change: { kind: 'delete', key: this.keyOf(row) } })
    return out
  }

  /** What the server will run, written out for the preview; a change that cannot be built shows why instead. */
  previews(): { kind: DbChange['kind']; sql: string; error: boolean }[] {
    return this.pairs().map(({ change }) => {
      try { return { kind: change.kind, sql: previewStatement(this.engine, this.plan.info, change), error: false } } catch (error) { return { kind: change.kind, sql: `-- ${(error as Error).message}`, error: true } }
    })
  }

  /** Checks every change the way the server will. Returns the first problem and marks its row. */
  problem(): string | null {
    const pairs = this.pairs()
    try { buildStatements(this.engine, this.plan.info, pairs.map((p) => p.change)); return null } catch (error) {
      const at = (error as { index?: number }).index ?? -1
      if (at >= 0 && pairs[at]) this.fail(pairs[at].row, at)
      return (error as Error).message
    }
  }

  fail(row: Row, index: number): void {
    const pair = this.pairs()[index]
    const columns = new Set<number>()
    if (pair?.change.kind === 'update') for (const column of this.cells.get(row)?.keys() ?? []) columns.add(column)
    if (pair?.change.kind === 'insert') for (const column of this.fresh.get(row)?.keys() ?? []) columns.add(column)
    if (!columns.size) this.plan.map.forEach((_, column) => columns.add(column))
    this.failed.set(row, columns)
  }

  failRow(index: number): void { const pair = this.pairs()[index]; if (pair) this.fail(pair.row, index) }

  /** A short name for a row in messages: its first piece of text, else its key. */
  label(row: Row): string {
    if (this.fresh.has(row)) {
      const text = [...this.fresh.get(row)!].map(([column, value]) => (this.isKey(column) ? null : value)).find((v) => typeof v === 'string' && v.trim())
      return typeof text === 'string' ? text.trim().replace(/\s+/g, ' ').slice(0, 40) : 'the new row'
    }
    for (let column = 0; column < row.length; column++) {
      const value = row[column]
      if (this.columnInfo(column)?.kind === 'text' && !this.isKey(column) && typeof value === 'string' && value.trim() && !isCut(value)) return value.trim().replace(/\s+/g, ' ').slice(0, 40)
    }
    return `row ${this.keyText(row)}`
  }

  keyText(row: Row): string { return this.plan.info.key.map((name, i) => `${name} ${cellText(row[this.plan.keyAt[i]])}`).join(', ') }

  summary(): string {
    const parts = [this.editedCells && `${this.editedCells} ${this.editedCells === 1 ? 'edit' : 'edits'}`, this.addedRows && `${this.addedRows} new ${this.addedRows === 1 ? 'row' : 'rows'}`, this.deletedRows && `${this.deletedRows} ${this.deletedRows === 1 ? 'delete' : 'deletes'}`]
    return parts.filter(Boolean).join(', ')
  }
}

export const toEngine = (connection: DbConnectionInfo): SqlEngine => (connection.engine === 'mongodb' ? 'sqlite' : connection.engine)
