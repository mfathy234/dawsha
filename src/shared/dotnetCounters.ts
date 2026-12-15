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

type RowKey = CounterKey | 'cpuTime' | 'cpuCount'

/** Reads both counter name styles: "CPU Usage (%)" and the dotnet.* names of .NET 9 and later. */
export function counterKey(name: string): RowKey | null {
  const lower = name.toLowerCase()
  if (/dotnet\.process\.cpu\.time/.test(lower)) return 'cpuTime'
  if (/dotnet\.process\.cpu\.count/.test(lower)) return 'cpuCount'
  if (/cpu usage/.test(lower)) return 'cpu'
  if (/working set|process\.memory\.working_set/.test(lower)) return 'memory'
  if (/gen 0 gc count|gc\.heap\.generation=gen0/.test(lower) && /collections|gc count/.test(lower)) return 'gc0'
  if (/gen 1 gc count|gc\.heap\.generation=gen1/.test(lower) && /collections|gc count/.test(lower)) return 'gc1'
  if (/gen 2 gc count|gc\.heap\.generation=gen2/.test(lower) && /collections|gc count/.test(lower)) return 'gc2'
  if (/allocation rate|heap\.total_allocated/.test(lower)) return 'alloc'
  return null
}

export interface CounterRow {
  time: string
  key: RowKey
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
    rows.push({ time: cells[0], key, value: key === 'memory' && /\(By\)/.test(cells[2]) ? value / 1048576 : value })
  }
  return rows
}

/** Reads the `Events` objects that are complete so far in a `--format json` file; `consumed` is how many characters were used. */
export function parseCounterJson(text: string): { rows: CounterRow[]; consumed: number } {
  const rows: CounterRow[] = []
  let consumed = 0
  for (const match of text.matchAll(/\{(?:[^{}"]|"(?:[^"\\]|\\.)*")*\}/g)) {
    consumed = (match.index ?? 0) + match[0].length
    let event: { timestamp?: unknown; name?: unknown; tags?: unknown; value?: unknown }
    try { event = JSON.parse(match[0]) } catch { continue }
    if (typeof event.timestamp !== 'string' || typeof event.name !== 'string' || typeof event.value !== 'number') continue
    const label = `${event.name}${typeof event.tags === 'string' && event.tags ? `[${event.tags}]` : ''}`
    const key = counterKey(label)
    if (!key) continue
    rows.push({ time: event.timestamp.slice(0, 19), key, value: key === 'memory' && /\(By\)/.test(label) ? event.value / 1048576 : event.value })
  }
  return { rows, consumed }
}

/** Rows that share a timestamp become one sample. Allocation bytes become MB; CPU time rates become a percent of all cores. */
export function foldSamples(rows: readonly CounterRow[], firstSeq: number): CounterSample[] {
  const samples: CounterSample[] = []
  let current: CounterSample | null = null
  let time = ''
  let cpuTime = 0
  let cpuCount = 1
  const close = (): void => {
    if (current && cpuTime > 0) current.cpu = Math.min(100, (cpuTime * 100) / cpuCount)
  }
  for (const row of rows) {
    if (!current || row.time !== time) {
      close()
      current = { seq: firstSeq + samples.length }
      samples.push(current)
      time = row.time
      cpuTime = 0
      cpuCount = 1
    }
    if (row.key === 'cpuTime') cpuTime += row.value
    else if (row.key === 'cpuCount') cpuCount = Math.max(1, row.value)
    else current[row.key] = row.key === 'alloc' ? row.value / 1048576 : row.value
  }
  close()
  return samples
}
