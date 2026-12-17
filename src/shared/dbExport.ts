import { MAX_CELL_CHARS, quoteIdentifier, toCsv, type DbCell, type DbEngine } from './dbConnections'

/** Pure formatters that turn a result grid into text others can paste: CSV, JSON, a Markdown table or SQL INSERTs. */
export const EXPORT_FORMATS = ['csv', 'json', 'markdown', 'sql'] as const
export type ExportFormat = typeof EXPORT_FORMATS[number]

export const EXPORT_LABELS: Record<ExportFormat, string> = { csv: 'CSV', json: 'JSON', markdown: 'Markdown table', sql: 'SQL INSERT statements' }
export const EXPORT_EXTENSIONS: Record<ExportFormat, string> = { csv: 'csv', json: 'json', markdown: 'md', sql: 'sql' }
export const MAX_EXPORT_CHARS = 32 * 1024 * 1024
export const INSERT_BATCH_ROWS = 100

type Grid = { columns: readonly string[]; rows: readonly (readonly DbCell[])[] }

export const isExportFormat = (value: unknown): value is ExportFormat =>
  typeof value === 'string' && (EXPORT_FORMATS as readonly string[]).includes(value)

/** RFC 4180: CRLF between records, quotes doubled, fields with commas, quotes or line breaks quoted. */
export function formatCsv(columns: readonly string[], rows: readonly (readonly DbCell[])[]): string {
  return toCsv(columns, rows as DbCell[][])
}

/** A pretty array of objects. Numbers, booleans and nulls keep their type; repeated column names keep the last value. */
export function formatJson(columns: readonly string[], rows: readonly (readonly DbCell[])[]): string {
  const objects = rows.map((row) => {
    const object: Record<string, DbCell> = {}
    columns.forEach((name, index) => { object[name] = row[index] ?? null })
    return object
  })
  return JSON.stringify(objects, null, 2)
}

const markdownCell = (cell: DbCell): string =>
  (cell === null ? '' : String(cell)).replace(/\\/g, '\\\\').replace(/\|/g, '\\|').replace(/\r\n|\r|\n/g, '<br>')

/** A GitHub-style table; pipes and line breaks inside values cannot break the layout. */
export function formatMarkdownTable(columns: readonly string[], rows: readonly (readonly DbCell[])[]): string {
  if (!columns.length) return ''
  const line = (cells: readonly string[]): string => `| ${cells.join(' | ')} |`
  return [line(columns.map(markdownCell)), line(columns.map(() => '---')), ...rows.map((row) => line(columns.map((_, index) => markdownCell(row[index] ?? null))))].join('\n')
}

function sqlLiteral(engine: DbEngine, cell: DbCell): string {
  if (cell === null) return 'NULL'
  if (typeof cell === 'number') return Number.isFinite(cell) ? String(cell) : 'NULL'
  if (typeof cell === 'boolean') return engine === 'sqlserver' ? (cell ? '1' : '0') : cell ? 'TRUE' : 'FALSE'
  const escaped = (engine === 'mysql' ? cell.replace(/\\/g, '\\\\') : cell).replace(/'/g, "''").replace(/\0/g, '')
  return (engine === 'sqlserver' && /[^\x00-\x7f]/.test(cell) ? 'N' : '') + `'${escaped}'`
}

/** INSERT statements for the rows, quoted for the engine, in batches so no single statement grows without bound. */
export function formatSqlInserts(
  tableName: string, columns: readonly string[], rows: readonly (readonly DbCell[])[], engine: DbEngine, schema = '', batch = INSERT_BATCH_ROWS
): string {
  if (!columns.length || !rows.length) return ''
  const quote = (name: string): string => quoteIdentifier(engine, name)
  const target = schema && engine !== 'sqlite' ? `${quote(schema)}.${quote(tableName)}` : quote(tableName)
  const size = Math.max(1, Math.min(engine === 'sqlserver' ? 1000 : 10_000, Math.floor(batch)))
  const head = `INSERT INTO ${target} (${columns.map(quote).join(', ')}) VALUES`
  const statements: string[] = []
  for (let start = 0; start < rows.length; start += size) {
    const values = rows.slice(start, start + size).map((row) => `  (${columns.map((_, index) => sqlLiteral(engine, row[index] ?? null)).join(', ')})`)
    statements.push(`${head}\n${values.join(',\n')};`)
  }
  return statements.join('\n')
}

export interface ExportSource extends Grid {
  engine: DbEngine
  table?: string
  schema?: string
}

export function formatRows(format: ExportFormat, source: ExportSource): string {
  switch (format) {
    case 'csv': return formatCsv(source.columns, source.rows)
    case 'json': return formatJson(source.columns, source.rows)
    case 'markdown': return formatMarkdownTable(source.columns, source.rows)
    case 'sql': return formatSqlInserts(source.table || 'table_name', source.columns, source.rows, source.engine, source.schema)
  }
}

/** A safe default file name for the save dialog. */
export function exportFileName(base: string, format: ExportFormat): string {
  const stem = base.replace(/[<>:"/\\|?*\x00-\x1f]/g, '_').replace(/[. ]+$/g, '').replace(/\s+/g, '-').slice(0, 60) || 'results'
  return `${stem}.${EXPORT_EXTENSIONS[format]}`
}

/** An execution plan as readable text: one column is the plan itself, several are laid out as aligned columns. */
export function planText(columns: readonly string[], rows: readonly (readonly DbCell[])[]): string {
  const cell = (value: DbCell | undefined): string => (value === null || value === undefined ? '' : String(value))
  if (columns.length === 1) return rows.map((row) => cell(row[0])).join('\n')
  const widths = columns.map((name, index) => Math.min(60, Math.max(name.length, ...rows.map((row) => cell(row[index]).replace(/\s+/g, ' ').length))))
  const line = (values: string[]): string => values.map((value, index) => value.replace(/\s+/g, ' ').slice(0, 60).padEnd(widths[index])).join('  ').trimEnd()
  return [line([...columns]), line(widths.map((width) => '-'.repeat(width))), ...rows.map((row) => line(columns.map((_, index) => cell(row[index]))))].join('\n')
}

/** A cell the server sent only in part: text capped at 4 KB or JSON cut at 2,000 characters. */
export const isCutCell = (cell: DbCell): boolean => typeof cell === 'string' && (cell.length > MAX_CELL_CHARS || (cell.length === 2001 && cell.endsWith('…')))

export interface ExportClipping { cells: number; rowsCut: boolean }

export function exportClipping(rows: readonly (readonly DbCell[])[], rowsCut: boolean): ExportClipping {
  let cells = 0
  for (const row of rows) for (const cell of row) if (isCutCell(cell)) cells += 1
  return { cells, rowsCut }
}

/** What an export leaves out, in words; empty when nothing was clipped. */
export function clippingNote(clipping: ExportClipping, rowCount: number): string {
  const parts: string[] = []
  if (clipping.rowsCut) parts.push(`only the first ${rowCount.toLocaleString()} rows of a larger result`)
  if (clipping.cells > 0) parts.push(`${clipping.cells.toLocaleString()} long ${clipping.cells === 1 ? 'value is' : 'values are'} cut short`)
  return parts.join(' and ')
}
