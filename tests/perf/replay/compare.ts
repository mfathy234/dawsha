/** Represents a terminal screen state. */
export interface Screen {
  lines: string[]
  cursor: { row: number; col: number }
}

/** Represents a specific mismatch between two screens. */
export type Mismatch =
  | { kind: 'line'; row: number; col: number; expected: string; actual: string }
  | { kind: 'cursor'; expected: { row: number; col: number }; actual: { row: number; col: number } }

/** Compares two terminal screens and returns a list of mismatches. */
export function compareScreens(expected: Screen, actual: Screen): Mismatch[] {
  const mismatches: Mismatch[] = []
  const maxLines = Math.max(expected.lines.length, actual.lines.length)

  for (let i = 0; i < maxLines; i++) {
    const expLine = expected.lines[i] ?? ''
    const actLine = actual.lines[i] ?? ''

    const strippedExp = expLine.replace(/ +$/, '')
    const strippedAct = actLine.replace(/ +$/, '')

    if (strippedExp !== strippedAct) {
      const expChars = Array.from(strippedExp)
      const actChars = Array.from(strippedAct)
      let col = 0

      while (col < expChars.length && col < actChars.length && expChars[col] === actChars[col]) {
        col++
      }

      mismatches.push({
        kind: 'line',
        row: i,
        col,
        expected: strippedExp,
        actual: strippedAct,
      })
    }
  }

  if (expected.cursor.row !== actual.cursor.row || expected.cursor.col !== actual.cursor.col) {
    mismatches.push({
      kind: 'cursor',
      expected: expected.cursor,
      actual: actual.cursor,
    })
  }

  return mismatches
}

/** Formats a list of mismatches into a human-readable string or "screens match". */
export function formatMismatches(list: readonly Mismatch[]): string {
  if (list.length === 0) {
    return 'screens match'
  }

  return list
    .map((m) => {
      if (m.kind === 'line') {
        return `row ${m.row} col ${m.col}: expected "${m.expected}" got "${m.actual}"`
      } else {
        return `cursor: expected ${m.expected.row},${m.expected.col} got ${m.actual.row},${m.actual.col}`
      }
    })
    .join('\n')
}
