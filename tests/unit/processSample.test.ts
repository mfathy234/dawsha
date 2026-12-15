import { describe, expect, it } from 'vitest'
import { createProcessTable } from '../../src/main/processSampler'
import {
  cpuPercent, cpuTimeMs, parseDockerStats, parseLiveLine, parsePosixLive, parsePosixTable, parseWindowsTable, type TableRow
} from '../../src/shared/processSample'

describe('process table parsing', () => {
  it('reads Windows rows and skips malformed ones', () => {
    const json = JSON.stringify([
      { pid: 10, ppid: 4, name: 'node.exe', cmd: 'node server.js', started: 1000, mem: 2048, cpu: 1500 },
      { pid: 'x', ppid: 1 }, { pid: 0, ppid: 1 }, null
    ])
    expect(parseWindowsTable(json)).toEqual([{ pid: 10, ppid: 4, name: 'node.exe', command: 'node server.js', startedAt: 1000, memoryBytes: 2048, cpuMs: 1500 }])
    expect(parseWindowsTable('not json')).toEqual([])
    expect(parseWindowsTable(JSON.stringify({ pid: 5, ppid: 1, name: 'a', cmd: '', started: 0, mem: 1, cpu: 2 }))).toHaveLength(1)
  })

  it('reads ps rows with start time, memory and cpu time', () => {
    const rows = parsePosixTable('  42     1 Mon Jan  2 15:04:05 2006  2048  00:01:30 /usr/bin/node server.js --port 3000\nbad line')
    expect(rows).toHaveLength(1)
    expect(rows[0]).toMatchObject({ pid: 42, ppid: 1, name: 'node', memoryBytes: 2048 * 1024, cpuMs: 90_000, command: '/usr/bin/node server.js --port 3000' })
    expect(rows[0].startedAt).toBe(Date.parse('Mon Jan  2 15:04:05 2006'))
  })

  it('reads ps cpu times', () => {
    expect(cpuTimeMs('0:03.50')).toBe(3500)
    expect(cpuTimeMs('1-02:00:00')).toBe(93_600_000)
    expect(cpuTimeMs('??')).toBeNull()
  })
})

describe('cpuPercent', () => {
  it('turns two totals into a percent of one core', () => {
    expect(cpuPercent({ cpuMs: 1000, at: 0 }, 1500, 2000)).toBe(25)
  })
  it('is unknown without a previous reading, after a restart or without time passing', () => {
    expect(cpuPercent(undefined, 5, 10)).toBeNull()
    expect(cpuPercent({ cpuMs: 9000, at: 0 }, 100, 2000)).toBeNull()
    expect(cpuPercent({ cpuMs: 0, at: 5 }, 100, 5)).toBeNull()
    expect(cpuPercent({ cpuMs: 0, at: 0 }, null, 5)).toBeNull()
  })
})

describe('live parsing', () => {
  it('reads sampler child lines', () => {
    expect(parseLiveLine('123 4096 777')).toEqual({ pid: 123, memoryKB: 4096, cpuMs: 777 })
    expect(parseLiveLine('--')).toBeNull()
  })

  it('reads ps rows for watched pids', () => {
    expect(parsePosixLive('  42  2048  1.5\n0 33 4\n42 bad 9')).toEqual([{ pid: 42, memoryMB: 2, cpu: 1.5 }])
  })

  it('reads docker stats and strips terminal escapes', () => {
    const rows = parseDockerStats('\x1b[2J\x1b[Hab12cd34ef56\t3.25%\t45.5MiB / 7.6GiB\nnope\nff00ff00ff00\t--\t1.5GiB / 2GiB')
    expect(rows).toEqual([{ id: 'ab12cd34ef56', cpu: 3.25, memoryMB: 46 }, { id: 'ff00ff00ff00', cpu: null, memoryMB: 1536 }])
  })
})

describe('createProcessTable', () => {
  const row = (cpuMs: number): TableRow => ({ pid: 7, ppid: 1, name: 'n', command: 'n', startedAt: 100, memoryBytes: 1, cpuMs })

  it('shares one read between callers inside the time to live and between overlapping callers', async () => {
    let reads = 0
    let clock = 0
    const table = createProcessTable(async () => { reads++; return [row(0)] }, () => clock, 2000)
    await Promise.all([table.get(), table.get(), table.get()])
    clock = 1000
    await table.get()
    expect(reads).toBe(1)
    clock = 3000
    await table.get()
    expect(reads).toBe(2)
  })

  it('computes cpu from the previous reading and forgets it when the process restarts', async () => {
    let clock = 0
    let next = row(0)
    const table = createProcessTable(async () => [next], () => clock, 0)
    expect((await table.get()).cpu.get(7)).toBeNull()
    clock = 2000
    next = row(1000)
    expect((await table.get()).cpu.get(7)).toBe(50)
    clock = 4000
    next = { ...row(5), startedAt: 999 }
    expect((await table.get()).cpu.get(7)).toBeNull()
  })

  it('recovers after a failed read', async () => {
    let fail = true
    const table = createProcessTable(async () => { if (fail) throw new Error('x'); return [] }, Date.now, 0)
    await expect(table.get()).rejects.toThrow()
    fail = false
    await expect(table.get()).resolves.toMatchObject({ rows: [] })
  })
})
