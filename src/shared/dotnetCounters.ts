/** Rows of `dotnet-counters collect --format csv`, folded into one sample per second. */

export type CounterKey = 'cpu' | 'memory' | 'gc0' | 'gc1' | 'gc2' | 'alloc'

export interface CounterSample {
  seq: number
  cpu?: number
  /** Working set in MB. */
  memory?: number
  gc0?: number
  gc1?: number
  gc2?: number
  /** Allocation rate in MB per second. */
  alloc?: number
}

export function counterKey(name: string): CounterKey | null {
  const lower = name.toLowerCase()
  if (/cpu usage|process\.cpu\.utilization/.test(lower)) return 'cpu'
  if (/working set|process\.memory\.usage/.test(lower)) return 'memory'
  if (/gen 0 gc count|gen-0-gc-count/.test(lower)) return 'gc0'
  if (/gen 1 gc count|gen-1-gc-count/.test(lower)) return 'gc1'
  if (/gen 2 gc count|gen-2-gc-count/.test(lower)) return 'gc2'
  if (/allocation rate|alloc-rate/.test(lower)) return 'alloc'
  return null
}

export interface CounterRow {
  time: string
  key: CounterKey
  value: number
}

function splitCsv(line: string): string[] {
  const out: string[] = []
  let cell = ''
  let quoted = false
  for (const char of line) {
    if (char === '"') quoted = !quoted
    else if (char === ',' && !quoted) { out.push(cell); cell = '' } else cell += char
  }
  out.push(cell)
  return out
}

export function parseCounterCsv(text: string): CounterRow[] {
  const rows: CounterRow[] = []
  for (const line of text.split(/\r?\n/)) {
    if (!line || /^Timestamp,/i.test(line)) continue
    const cells = splitCsv(line)
    if (cells.length < 5) continue
    const key = counterKey(cells[2])
    const value = Number(cells[4])
    if (!key || !Number.isFinite(value)) continue
    rows.push({ time: cells[0], key, value })
  }
  return rows
}

/** Rows that share a timestamp become one sample. Allocation bytes become MB. */
export function foldSamples(rows: readonly CounterRow[], firstSeq: number): CounterSample[] {
  const samples: CounterSample[] = []
  let current: CounterSample | null = null
  let time = ''
  for (const row of rows) {
    if (!current || row.time !== time) {
      current = { seq: firstSeq + samples.length }
      samples.push(current)
      time = row.time
    }
    current[row.key] = row.key === 'alloc' ? row.value / 1048576 : row.value
  }
  return samples
}
