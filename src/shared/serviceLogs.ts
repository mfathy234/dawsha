import type { RunSnapshot } from './runCommands'

export function serviceLines(runs: readonly Pick<RunSnapshot, 'name' | 'output'>[], query: string, severity: string, limit = 400) {
  const needle = query.trim().toLowerCase()
  const rows: { name: string; message: string; level: string }[] = []
  for (let i = runs.length - 1; i >= 0 && rows.length < limit; i--) {
    const { name, output } = runs[i]
    const lines = output.split(/[\r\n]+/)
    for (let j = lines.length - 1; j >= 0 && rows.length < limit; j--) {
      const message = lines[j].replace(/\x1b\[[0-9;]*m/g, '').trimEnd()
      if (!message || !`${name} ${message}`.toLowerCase().includes(needle)) continue
      const level = /\b(error|failed|fatal|exception|fail)\b/i.test(message) ? 'error'
        : /\bwarn(ing)?\b/i.test(message) ? 'warn' : 'info'
      if (!severity || level === severity) rows.push({ name, level, message })
    }
  }
  return rows.reverse()
}

export type LogRow = { name: string; message: string; level: string }

/**
 * How to bring the rows on screen up to date with the newest ones. A stream that only grew at its end gives `append`,
 * so the pane adds the new rows and drops the old ones instead of rebuilding all 400.
 */
export function planRowUpdate(shown: readonly LogRow[], next: readonly LogRow[]): { mode: 'same' } | { mode: 'append'; from: number; drop: number } | { mode: 'rebuild' } {
  if (!shown.length) return next.length ? { mode: 'append', from: 0, drop: 0 } : { mode: 'same' }
  const same = (a: LogRow, b: LogRow) => a.message === b.message && a.name === b.name && a.level === b.level
  const last = shown[shown.length - 1]
  for (let k = next.length - 1; k >= 0; k--) {
    if (!same(next[k], last)) continue
    let aligned = true
    for (let back = 1; back <= Math.min(3, shown.length - 1, k); back++) {
      if (!same(next[k - back], shown[shown.length - 1 - back])) { aligned = false; break }
    }
    if (!aligned) continue
    const from = k + 1
    const drop = shown.length - from
    if (drop < 0) return { mode: 'rebuild' }
    return from === next.length && drop === 0 ? { mode: 'same' } : { mode: 'append', from, drop }
  }
  return { mode: 'rebuild' }
}
