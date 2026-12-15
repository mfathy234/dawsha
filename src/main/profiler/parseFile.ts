import { readFile } from 'node:fs/promises'
import { parseSpeedscope, type FlameData, type SpeedscopeFile } from '../../shared/speedscope'

/** One IPC message stays well under 5 MB: the tree is cut down further if its JSON is too big. */
export function capPayload(flame: FlameData, limit = 4 * 1024 * 1024): FlameData {
  let current = flame
  let guard = 0
  while (JSON.stringify(current).length > limit && guard < 8) {
    guard += 1
    current = shrink(current, Math.floor(current.rows.length / 2))
  }
  return current
}

function shrink(flame: FlameData, keep: number): FlameData {
  const sorted = flame.rows.map((row) => row[2]).sort((a, b) => b - a)
  const threshold = sorted[Math.min(keep, sorted.length - 1)] ?? 0
  const map = new Map<number, number>()
  const rows: FlameData['rows'] = []
  flame.rows.forEach((row, index) => {
    if (index !== 0 && (row[2] <= threshold || !map.has(row[4]))) return
    map.set(index, rows.length)
    rows.push([row[0], row[1], row[2], row[3], index === 0 ? -1 : map.get(row[4]) ?? 0])
  })
  return { ...flame, rows, hot: flame.hot.slice(0, Math.max(100, keep)), truncated: true }
}

/** Reads a speedscope file and returns its capped call tree. The heavy work: it runs in the trace-parser process in the app. */
export async function parseTraceFile(file: string): Promise<FlameData> {
  return capPayload(await parseSpeedscope(JSON.parse(await readFile(file, 'utf8')) as SpeedscopeFile))
}

export type TraceParser = (file: string) => Promise<FlameData>
