import { MAX_CELL_CHARS, MAX_PAYLOAD_CHARS, MAX_RESULT_ROWS, cellOf, type DbCell, type DbQueryResult } from './dbConnections'

/** Cuts one cell to 4 KB of text; binary values were already turned into their size by `cellOf`. */
export function capCell(cell: DbCell): DbCell {
  return typeof cell === 'string' && cell.length > MAX_CELL_CHARS ? cell.slice(0, MAX_CELL_CHARS) + '…' : cell
}

const sizeOf = (cell: DbCell): number => (typeof cell === 'string' ? cell.length : 8) + 1

/**
 * Builds the result the renderer receives: rows arrive one past the cap so we know there are more, and the whole
 * payload stays under 5 MB. Anything cut sets `truncated`, which the grid says out loud.
 */
export function finishResult(input: { columns: string[]; rows: readonly (readonly unknown[])[]; ms: number; affected?: number; maxRows?: number }): DbQueryResult {
  const maxRows = Math.min(input.maxRows ?? MAX_RESULT_ROWS, MAX_RESULT_ROWS)
  const rows: DbCell[][] = []
  let budget = MAX_PAYLOAD_CHARS
  let truncated = input.rows.length > maxRows
  for (const source of input.rows.slice(0, maxRows)) {
    const row = source.map((value) => capCell(cellOf(value)))
    const cost = row.reduce((sum: number, cell) => sum + sizeOf(cell), 0)
    if (cost > budget) { truncated = true; break }
    budget -= cost
    rows.push(row)
  }
  return { columns: input.columns, rows, rowCount: rows.length, truncated, ms: input.ms, ...(input.affected === undefined ? {} : { affected: input.affected }) }
}
