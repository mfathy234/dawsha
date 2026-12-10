export function parseData(text: string, format: 'csv' | 'json'): Record<string, string>[] {
  if (format === 'json') {
    const parsed: unknown = JSON.parse(text)
    if (!Array.isArray(parsed) || parsed.some(row => !row || typeof row !== 'object' || Array.isArray(row))) throw new Error('Runner JSON must be an array of objects')
    return parsed.map(row => Object.fromEntries(Object.entries(row).map(([key, value]) => [key, typeof value === 'string' ? value : JSON.stringify(value)])))
  }
  const rows: string[][] = []; let row: string[] = []; let value = ''; let quoted = false
  const source = text.replace(/^\uFEFF/, '')
  for (let index = 0; index < source.length; index++) {
    const ch = source[index]
    if (ch === '"') {
      if (quoted && source[index + 1] === '"') { value += '"'; index++ } else quoted = !quoted
    } else if (!quoted && (ch === ',' || ch === '\n' || ch === '\r')) {
      row.push(value); value = ''
      if (ch !== ',') { if (row.some(Boolean)) rows.push(row); row = []; if (ch === '\r' && source[index + 1] === '\n') index++ }
    } else value += ch
  }
  if (quoted) throw new Error('Runner CSV contains an unterminated quoted field')
  row.push(value); if (row.some(Boolean)) rows.push(row)
  const header = rows.shift() ?? []
  if (new Set(header).size !== header.length) throw new Error('Runner CSV contains duplicate column names')
  return rows.map(values => Object.fromEntries(header.map((key, i) => [key, values[i] ?? ''])))
}
