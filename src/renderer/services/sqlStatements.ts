/** Splits SQL into statements at semicolons that are not inside quotes or comments. */
export interface SqlStatement { readonly from: number; readonly to: number; readonly text: string }

export function splitStatements(sql: string): SqlStatement[] {
  const out: SqlStatement[] = []
  let start = 0
  let i = 0
  const push = (end: number): void => {
    const raw = sql.slice(start, end)
    const lead = raw.length - raw.trimStart().length
    const text = raw.trim()
    if (text) out.push({ from: start + lead, to: start + lead + text.length, text })
  }
  while (i < sql.length) {
    const ch = sql[i]
    const next = sql[i + 1]
    if (ch === '-' && next === '-') { const end = sql.indexOf('\n', i); i = end < 0 ? sql.length : end; continue }
    if (ch === '/' && next === '*') { const end = sql.indexOf('*/', i + 2); i = end < 0 ? sql.length : end + 2; continue }
    if (ch === "'" || ch === '"' || ch === '`' || ch === '[') {
      const close = ch === '[' ? ']' : ch
      let j = i + 1
      while (j < sql.length) {
        if (sql[j] === close) { if (sql[j + 1] === close && close !== ']') { j += 2; continue } break }
        j++
      }
      i = j + 1
      continue
    }
    if (ch === ';') { push(i); start = i + 1 }
    i++
  }
  push(sql.length)
  return out
}

/** The statement the cursor is in, or the nearest one before it when the cursor sits between statements. */
export function statementAt(sql: string, offset: number): string {
  const all = splitStatements(sql)
  if (all.length === 0) return ''
  const inside = all.find((s) => offset >= s.from && offset <= s.to + 1)
  if (inside) return inside.text
  const before = [...all].reverse().find((s) => s.to <= offset)
  return (before ?? all[0]).text
}
