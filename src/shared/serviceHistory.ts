/** Rolling CPU and memory history for the resource monitor. Pure, so the view and its tests share it. */

export const SAMPLE_INTERVAL_MS = 2000
export const HISTORY_RANGES = [
  { label: 'Last 60 seconds', seconds: 60, ticks: ['60s', '45s', '30s', '15s'] },
  { label: 'Last 5 minutes', seconds: 300, ticks: ['5m', '3m 45s', '2m 30s', '1m 15s'] },
  { label: 'Last 15 minutes', seconds: 900, ticks: ['15m', '11m 15s', '7m 30s', '3m 45s'] }
] as const
const CAPACITY = HISTORY_RANGES[HISTORY_RANGES.length - 1].seconds * 1000 / SAMPLE_INTERVAL_MS

export interface ResourceSample {
  at: number
  cpu: number | null
  memoryMB: number
}

export interface SeriesStats {
  latest: number
  peak: number
  average: number
}

/** A fixed-size ring that drops the oldest entry when full. */
export class HistoryRing<T> {
  private items: T[] = []
  constructor(readonly capacity: number) {
    if (!Number.isInteger(capacity) || capacity < 1) throw new Error('A history needs room for at least one sample.')
  }

  push(item: T): void {
    this.items.push(item)
    if (this.items.length > this.capacity) this.items.shift()
  }

  values(): readonly T[] { return this.items }
  get size(): number { return this.items.length }
}

/** One ring per process id; a process that disappears from the scan loses its history. */
export class ServiceHistory {
  private readonly rings = new Map<number, HistoryRing<ResourceSample>>()

  record(at: number, processes: readonly { pid: number; memoryMB: number; cpu: number | null }[], tracked: Iterable<number>): void {
    const live = new Map(processes.map((p) => [p.pid, p]))
    const keep = new Set<number>()
    for (const pid of tracked) {
      keep.add(pid)
      const found = live.get(pid)
      if (!found) continue
      const ring = this.rings.get(pid) ?? new HistoryRing<ResourceSample>(CAPACITY)
      ring.push({ at, cpu: found.cpu, memoryMB: found.memoryMB })
      this.rings.set(pid, ring)
    }
    for (const pid of [...this.rings.keys()]) if (!keep.has(pid)) this.rings.delete(pid)
  }

  /** Samples taken in the last `seconds` seconds up to `now`, oldest first. */
  window(pid: number, seconds: number, now: number): ResourceSample[] {
    const from = now - seconds * 1000
    return (this.rings.get(pid)?.values() ?? []).filter((sample) => sample.at >= from)
  }

  clear(): void { this.rings.clear() }
}

export function seriesStats(values: readonly number[]): SeriesStats | null {
  if (!values.length) return null
  const total = values.reduce((sum, value) => sum + value, 0)
  return { latest: values[values.length - 1], peak: Math.max(...values), average: total / values.length }
}

/** Upper edge of a graph: a round number above the peak so a flat line does not sit on the border. */
export function graphCeiling(peak: number, step: number): number {
  return Math.max(step, Math.ceil((peak * 1.25) / step) * step)
}

/** SVG path points for a series laid across a width x height box, newest sample on the right edge. */
export function sparkPoints(values: readonly number[], width: number, height: number, ceiling: number, slots: number): [number, number][] {
  if (!values.length || ceiling <= 0) return []
  const stepX = slots > 1 ? width / (slots - 1) : 0
  const offset = slots - values.length
  return values.map((value, index) => [
    +((offset + index) * stepX).toFixed(1),
    +(height - height * Math.min(1, Math.max(0, value) / ceiling)).toFixed(1)
  ])
}

export const linePath = (points: readonly [number, number][]): string =>
  points.map(([x, y], index) => `${index ? 'L' : 'M'}${x} ${y}`).join(' ')
