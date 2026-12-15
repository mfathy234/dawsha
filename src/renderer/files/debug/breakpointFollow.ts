import type { SourceBreakpoint } from '../../../shared/debug'

/** Where each breakpoint line moves after an edit, found from the lines the edit left alone at the top and bottom; a breakpoint on a line that was deleted goes away. */
export function followEdit(before: readonly string[], after: readonly string[], items: readonly SourceBreakpoint[]): SourceBreakpoint[] {
  let top = 0
  const limit = Math.min(before.length, after.length)
  while (top < limit && before[top] === after[top]) top++
  if (top === before.length && top === after.length) return [...items]
  let bottom = 0
  while (bottom < limit - top && before[before.length - 1 - bottom] === after[after.length - 1 - bottom]) bottom++
  const oldEnd = before.length - bottom
  const newEnd = after.length - bottom
  const delta = after.length - before.length
  const moved: SourceBreakpoint[] = []
  for (const item of items) {
    const index = item.line - 1
    let next: number | null
    if (index < top) next = index
    else if (index >= oldEnd) next = index + delta
    else next = insideChange(before, after, index, top, newEnd)
    if (next !== null && next >= 0 && next < after.length && !moved.some((other) => other.line === next + 1)) moved.push({ ...item, line: next + 1 })
  }
  return moved.sort((a, b) => a.line - b.line)
}

function insideChange(before: readonly string[], after: readonly string[], index: number, top: number, newEnd: number): number | null {
  const text = before[index].trim()
  if (text) {
    let best: number | null = null
    for (let at = top; at < newEnd; at++) {
      if (after[at].trim() === text && (best === null || Math.abs(at - index) < Math.abs(best - index))) best = at
    }
    if (best !== null) return best
  }
  const oldSize = before.length - (after.length - newEnd) - top
  return oldSize === newEnd - top ? index : null
}

export const linesOf = (count: number, textOf: (line: number) => string): string[] => Array.from({ length: count }, (_, index) => textOf(index + 1))
