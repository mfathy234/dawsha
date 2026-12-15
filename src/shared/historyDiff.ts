import { diffLines, splitLines } from './lineDiff'

export type DiffRow =
  | { kind: 'add' | 'del' | 'same'; text: string }
  | { kind: 'fold'; count: number }

/** The lines that differ between an earlier version and the current text, with unchanged runs folded away except `context` lines around a change. */
export function foldedDiff(before: string, now: string, context = 2): DiffRow[] {
  const ops = diffLines(splitLines(before), splitLines(now))
  const near = ops.map(() => false)
  ops.forEach((op, index) => {
    if (op.type === 'same') return
    for (let at = Math.max(0, index - context); at <= Math.min(ops.length - 1, index + context); at++) near[at] = true
  })
  const rows: DiffRow[] = []
  let hidden = 0
  ops.forEach((op, index) => {
    if (!near[index]) { hidden++; return }
    if (hidden > 0) rows.push({ kind: 'fold', count: hidden })
    hidden = 0
    rows.push({ kind: op.type, text: op.line })
  })
  if (hidden > 0 && rows.length > 0) rows.push({ kind: 'fold', count: hidden })
  return rows
}

export const hasChanges = (rows: readonly DiffRow[]): boolean => rows.some((row) => row.kind === 'add' || row.kind === 'del')

/** "10:31" today, "Yesterday 17:20" the day before, a date otherwise. */
export function whenLabel(at: number, now: number): string {
  const date = new Date(at)
  const clock = `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`
  const days = dayIndex(now) - dayIndex(at)
  if (days <= 0) return clock
  if (days === 1) return `Yesterday ${clock}`
  return `${date.toLocaleDateString(undefined, { month: 'short', day: 'numeric' })} ${clock}`
}

export function dayGroup(at: number, now: number): string {
  const days = dayIndex(now) - dayIndex(at)
  if (days <= 0) return 'Today'
  if (days === 1) return 'Yesterday'
  return new Date(at).toLocaleDateString(undefined, { month: 'long', day: 'numeric' })
}

function dayIndex(at: number): number {
  const date = new Date(at)
  return Math.floor(new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime() / 86_400_000)
}
