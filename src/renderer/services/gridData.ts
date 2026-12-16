import type { DbCell } from '../../shared/dbConnections'

export const ROW_HEIGHT = 30
const OVERSCAN = 6
const SAMPLE_ROWS = 100
const MIN_COLUMN = 80
const MAX_COLUMN = 320
const CHAR = 8

/** Column widths from the header and the first 100 rows, so a later row never reflows the grid. */
export function columnWidths(columns: readonly string[], rows: readonly DbCell[][]): number[] {
  return columns.map((name, index) => {
    let longest = name.length
    for (const row of rows.slice(0, SAMPLE_ROWS)) longest = Math.max(longest, String(row[index] ?? 'NULL').length)
    return Math.max(MIN_COLUMN, Math.min(MAX_COLUMN, longest * CHAR + 28))
  })
}

/** The rows that need nodes for a scroll position: the visible window plus a few either side. */
export function visibleRange(scrollTop: number, viewport: number, total: number): { start: number; end: number } {
  const start = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN)
  const end = Math.min(total, Math.ceil((scrollTop + viewport) / ROW_HEIGHT) + OVERSCAN)
  return { start, end }
}

export type SortState = { column: number; dir: 'asc' | 'desc' } | null

/** The text a cell copies as: NULL stays empty so pasting into a sheet keeps it blank. */
export function cellText(cell: DbCell): string {
  if (cell === null) return ''
  // Doubles like 526.3199999999999 read as the decimal that was stored.
  if (typeof cell === 'number' && !Number.isInteger(cell)) return String(Number(cell.toPrecision(15)))
  return String(cell)
}

/** Numbers compare as numbers, everything else as text with numeric runs in order; NULL sorts last. */
export function compareCells(a: DbCell, b: DbCell): number {
  if (a === b) return 0
  if (a === null) return 1
  if (b === null) return -1
  if (typeof a === 'number' && typeof b === 'number') return a - b
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' })
}

export function rowAsJson(columns: readonly string[], row: readonly DbCell[]): string {
  return JSON.stringify(Object.fromEntries(columns.map((name, index) => [name, row[index] ?? null])), null, 2)
}

/** A value shown whole: JSON is indented, anything else is returned as it is. */
export function prettyValue(cell: DbCell): { text: string; json: boolean } {
  if (cell === null) return { text: 'NULL', json: false }
  const text = cellText(cell)
  const trimmed = text.trim()
  if ((trimmed.startsWith('{') && trimmed.endsWith('}')) || (trimmed.startsWith('[') && trimmed.endsWith(']'))) {
    try { return { text: JSON.stringify(JSON.parse(trimmed), null, 2), json: true } } catch { /* not JSON: show it as written */ }
  }
  return { text, json: false }
}
