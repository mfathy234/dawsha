import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { diffHeaps, parseGcdumpReport } from '../../src/shared/gcdumpReport'
import { foldSamples, parseCounterCsv } from '../../src/shared/dotnetCounters'

const fixture = (name: string): string => readFileSync(join(__dirname, 'fixtures', 'profiler', name), 'utf8')

describe('dotnet-gcdump report', () => {
  it('reads the totals and the type table', () => {
    const report = parseGcdumpReport(fixture('gcdump-1.txt'))
    expect(report.totalBytes).toBe(117850000)
    expect(report.totalObjects).toBe(70000)
    expect(report.types).toHaveLength(4)
    expect(report.types[0]).toEqual({ name: 'System.String', bytes: 2760000, count: 48210 })
  })

  it('diffs two snapshots by type, biggest size change first, and skips unchanged types', () => {
    const diff = diffHeaps(parseGcdumpReport(fixture('gcdump-1.txt')), parseGcdumpReport(fixture('gcdump-2.txt')))
    expect(diff.bytesDelta).toBe(19300000)
    expect(diff.rows.map((row) => row.name)).toEqual(['System.String', 'Shop.Orders.OrderLine', 'System.Byte[]', 'Shop.Orders.Order<int>'])
    expect(diff.rows[1]).toMatchObject({ countBefore: 3200, countAfter: 15680, countDelta: 12480, bytesDelta: 798720 })
    expect(diff.objectsAdded).toBe(13680 + 12480 + 2570 + 1000)
  })

  it('shows types that disappeared as negative changes', () => {
    const a = { totalBytes: 100, totalObjects: 2, types: [{ name: 'Gone', bytes: 100, count: 2 }] }
    const b = { totalBytes: 0, totalObjects: 0, types: [] }
    expect(diffHeaps(a, b).rows[0]).toMatchObject({ name: 'Gone', countDelta: -2, bytesDelta: -100 })
  })
})

describe('dotnet-counters csv', () => {
  it('folds the rows of one timestamp into one sample', () => {
    const rows = parseCounterCsv(fixture('counters.csv'))
    const samples = foldSamples(rows, 1)
    expect(samples).toHaveLength(12)
    expect(samples[0]).toEqual({ seq: 1, memory: 180, cpu: 20, gc0: 5, gc1: 1, gc2: 0, alloc: 41 })
    expect(samples[11].seq).toBe(12)
  })

  it('ignores the header, unknown counters and a half-written line', () => {
    const rows = parseCounterCsv('Timestamp,Provider,Counter Name,Counter Type,Mean/Increment\n1,System.Runtime,Unknown (x),Metric,5\n1,System.Runtime,CPU Usage (%),Metric,12\n1,System.Runtime,Work')
    expect(rows).toEqual([{ time: '1', key: 'cpu', value: 12 }])
  })
})
