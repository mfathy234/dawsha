import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { diffHeaps, parseGcdumpReport } from '../../src/shared/gcdumpReport'
import { foldSamples, parseCounterCsv, parseCounterJson } from '../../src/shared/dotnetCounters'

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

  it('reads the dotnet.* counter names of newer runtimes', () => {
    const lines = ['Timestamp,Provider,Counter Name,Counter Type,Mean/Increment', 't1,System.Runtime,dotnet.process.cpu.count ({cpu}),Metric,4',
      't1,System.Runtime,dotnet.process.cpu.time (s / 1 sec)[cpu.mode=user],Rate,0.3', 't1,System.Runtime,dotnet.process.cpu.time (s / 1 sec)[cpu.mode=system],Rate,0.1',
      't1,System.Runtime,dotnet.process.memory.working_set (By),Metric,31457280', 't1,System.Runtime,dotnet.gc.collections ({collection} / 1 sec)[gc.heap.generation=gen2],Rate,2',
      't1,System.Runtime,dotnet.gc.last_collection.heap.size (By)[gc.heap.generation=gen2],Metric,9', 't1,System.Runtime,dotnet.gc.heap.total_allocated (By / 1 sec),Rate,2097152']
    expect(foldSamples(parseCounterCsv(lines.join('\n')), 1)).toEqual([{ seq: 1, cpu: 10, memory: 30, gc2: 2, alloc: 2 }])
  })

  it('ignores the header, unknown counters and a half-written line', () => {
    const rows = parseCounterCsv('Timestamp,Provider,Counter Name,Counter Type,Mean/Increment\n1,System.Runtime,Unknown (x),Metric,5\n1,System.Runtime,CPU Usage (%),Metric,12\n1,System.Runtime,Work')
    expect(rows).toEqual([{ time: '1', key: 'cpu', value: 12 }])
  })

  it('reads complete events from a json file that is still being written', () => {
    const event = (name: string, tags: string, value: number): string => `{ "timestamp": "2026-12-15T16:32:35.19+02:00", "provider": "System.Runtime", "name": "${name}", "tags": "${tags}", "counterType": "Metric", "value": ${value} }`
    const text = `{ "TargetProcess": "dotnet", "Events": [${event('dotnet.process.memory.working_set (By)', '', 52428800)},${event('dotnet.gc.collections ({collection} / 1 sec)', 'gc.heap.generation=gen1', 3)},{ "timestamp": "2026-12-15T16:32:3`
    const { rows, consumed } = parseCounterJson(text)
    expect(rows).toEqual([{ time: '2026-12-15T16:32:35', key: 'memory', value: 50 }, { time: '2026-12-15T16:32:35', key: 'gc1', value: 3 }])
    expect(text.slice(consumed)).toBe(',{ "timestamp": "2026-12-15T16:32:3')
  })
})
