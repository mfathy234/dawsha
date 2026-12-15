/** Rolling CPU and memory history for the resource monitor. Pure, so the view and its tests share it. */

export const SAMPLE_INTERVAL_MS = 2000
export const HISTORY_RANGES = [
  { label: 'Last 60 seconds', seconds: 60, ticks: ['60s', '45s', '30s', '15s'] },
  { label: 'Last 5 minutes', seconds: 300, ticks: ['5m', '3m 45s', '2m 30s', '1m 15s'] },
  { label: 'Last 15 minutes', seconds: 900, ticks: ['15m', '11m 15s', '7m 30s', '3m 45s'] }
] as const
/** 150 points per series: five minutes at the sample rate, and fifteen minutes from averages of three samples. */
export const SERIES_POINTS = 150
export const COARSE_EVERY = 3
export const MAX_SERIES = 32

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

interface Series {
  fine: HistoryRing<ResourceSample>
  coarse: HistoryRing<ResourceSample>
  pending: ResourceSample[]
}

export interface Reading { key: string; memoryMB: number; cpu: number | null }

const mean = (values: number[]): number => values.reduce((sum, value) => sum + value, 0) / values.length

/**
 * One series per service. The key carries the pid and start time, so a restarted process starts a fresh series.
 * Nothing is persisted.
 */
export class ServiceHistory {
  private readonly series = new Map<string, Series>()

  record(at: number, readings: readonly Reading[], tracked: Iterable<string>): void {
    const keep = new Set(tracked)
    for (const reading of readings) {
      if (!keep.has(reading.key)) continue
      let entry = this.series.get(reading.key)
      if (!entry) {
        if (this.series.size >= MAX_SERIES) continue
        entry = { fine: new HistoryRing(SERIES_POINTS), coarse: new HistoryRing(SERIES_POINTS), pending: [] }
        this.series.set(reading.key, entry)
      }
      const sample = { at, cpu: reading.cpu, memoryMB: reading.memoryMB }
      entry.fine.push(sample)
      entry.pending.push(sample)
      if (entry.pending.length >= COARSE_EVERY) {
        const cpus = entry.pending.flatMap((p) => (p.cpu === null ? [] : [p.cpu]))
        entry.coarse.push({ at, cpu: cpus.length ? mean(cpus) : null, memoryMB: mean(entry.pending.map((p) => p.memoryMB)) })
        entry.pending = []
      }
    }
    for (const key of [...this.series.keys()]) if (!keep.has(key)) this.series.delete(key)
  }

  /** Samples taken in the last `seconds` seconds up to `now`, oldest first. Past five minutes the averaged ring answers. */
  window(key: string, seconds: number, now: number): ResourceSample[] {
    const entry = this.series.get(key)
    if (!entry) return []
    const from = now - seconds * 1000
    return (seconds > (SERIES_POINTS * SAMPLE_INTERVAL_MS) / 1000 ? entry.coarse : entry.fine).values().filter((sample) => sample.at >= from)
  }

  clear(): void { this.series.clear() }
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
