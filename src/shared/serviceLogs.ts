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
