import type { LineChange } from '../changeHunks'

/** The shape Monaco's diff editor reports each change in. An empty side has end 0 and names the line it comes after. */
export interface MonacoLineChange {
  originalStartLineNumber: number
  originalEndLineNumber: number
  modifiedStartLineNumber: number
  modifiedEndLineNumber: number
}

/** Monaco's changes as the 0-based, end-exclusive line runs the hunk builder takes. */
export function toLineChanges(changes: readonly MonacoLineChange[]): LineChange[] {
  return changes.map((change) => {
    const inserted = change.originalEndLineNumber === 0
    const deleted = change.modifiedEndLineNumber === 0
    return {
      baseStart: inserted ? change.originalStartLineNumber : change.originalStartLineNumber - 1,
      baseEnd: inserted ? change.originalStartLineNumber : change.originalEndLineNumber,
      curStart: deleted ? change.modifiedStartLineNumber : change.modifiedStartLineNumber - 1,
      curEnd: deleted ? change.modifiedStartLineNumber : change.modifiedEndLineNumber
    }
  })
}

/** The 1-based lines of the current text that a change added or replaced. */
export function addedLinesOf(changes: readonly MonacoLineChange[]): number[] {
  const lines: number[] = []
  for (const change of changes) {
    if (change.modifiedEndLineNumber === 0) continue
    for (let line = change.modifiedStartLineNumber; line <= change.modifiedEndLineNumber; line += 1) lines.push(line)
  }
  return lines
}

/** The first line of each change in the current text, in order: where F7 stops. */
export function changeStartLines(changes: readonly MonacoLineChange[], lineCount: number): number[] {
  return changes.map((change) => Math.min(Math.max(change.modifiedStartLineNumber, 1), lineCount))
}
