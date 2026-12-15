import { cpSync, existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { stubBackend } from '../../src/main/profiler/backend'
import { ProfilerService } from '../../src/main/profiler/service'

let stub = ''
let data = ''
let service: ProfilerService

beforeEach(() => {
  const root = mkdtempSync(join(tmpdir(), 'dawsha-profiler-'))
  stub = join(root, 'stub')
  data = join(root, 'data')
  cpSync(join(__dirname, 'fixtures', 'profiler'), stub, { recursive: true })
  service = new ProfilerService(stubBackend(stub), data)
})
afterEach(async () => { await service.closeAll() })

const wait = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms))

describe('profiler service', () => {
  it('reports which tools are missing and installs one by name', async () => {
    writeFileSync(join(stub, 'missing.txt'), 'dotnet-trace\ndotnet-counters')
    const before = await service.status()
    expect(before.tools).toEqual({ 'dotnet-trace': false, 'dotnet-counters': false, 'dotnet-gcdump': true })
    expect(await service.install('dotnet-trace')).toEqual({ ok: true })
    expect((await service.status()).tools['dotnet-trace']).toBe(true)
    expect(readFileSync(join(stub, 'installs.log'), 'utf8')).toBe('dotnet tool install -g dotnet-trace\n')
    expect((await service.install('rm -rf' as never)).ok).toBe(false)
  })

  it('tails the counters file and only returns samples after the one the view has', async () => {
    expect((await service.countersStart(18420)).ok).toBe(true)
    await wait(700)
    const first = await service.countersRead(0)
    expect(first.running).toBe(true)
    expect(first.samples.length).toBeGreaterThan(0)
    const last = first.samples[first.samples.length - 1].seq
    await wait(600)
    const next = await service.countersRead(last)
    expect(next.samples.every((sample) => sample.seq > last)).toBe(true)
    await service.countersStop()
    expect(await service.countersRead(0)).toEqual({ running: false, samples: [] })
  })

  it('records, stops, parses the trace and lists it', async () => {
    expect((await service.recordStart(18420, 'Shop.Api')).ok).toBe(true)
    expect((await service.recordStart(18420, 'Shop.Api')).ok).toBe(false)
    const stopped = await service.recordStop()
    expect(stopped.ok).toBe(true)
    if (!stopped.ok) return
    expect(stopped.flame.totalMs).toBe(130)
    expect(stopped.trace.label).toBe('Shop.Api')
    expect((await service.traces()).map((trace) => trace.id)).toEqual([stopped.trace.id])
    expect((await service.openTrace('../escape')).ok).toBe(false)
  })

  it('keeps duration and sample count beside the trace, and exports the file or the hot-spot table without a payload', async () => {
    await service.recordStart(18420, 'Shop.Api')
    const stopped = await service.recordStop()
    if (!stopped.ok) throw new Error(stopped.error)
    await wait(100)
    expect((await service.traces())[0]).toMatchObject({ durationMs: 130, samples: 11 })
    const target = join(data, 'out.json')
    expect(await service.exportTo(stopped.trace.id, 'trace', target)).toEqual({ ok: true })
    expect(JSON.parse(readFileSync(target, 'utf8')).profiles).toHaveLength(2)
    const csv = join(data, 'hot.csv')
    expect((await service.exportTo(stopped.trace.id, 'hot', csv)).ok).toBe(true)
    const lines = readFileSync(csv, 'utf8').trim().split('\n')
    expect(lines[0]).toBe('Method,Self ms,Total ms,Kind')
    expect(lines[1]).toBe('"Shop.Orders.OrderService.Load(Guid)",40,80,App code')
    expect((await service.exportTo('../x', 'trace', csv)).ok).toBe(false)
    expect(existsSync(join(data, 'x'))).toBe(false)
  })

  it('takes two heap snapshots and diffs them, also after a restart of the service', async () => {
    const a = await service.heapTake(18420, 'Shop.Api')
    const b = await service.heapTake(18420, 'Shop.Api')
    expect(a.ok && b.ok).toBe(true)
    if (!a.ok || !b.ok) return
    const diff = await service.heapDiff(a.snapshot.id, b.snapshot.id)
    expect(diff.ok && diff.diff.rows[0].name).toBe('System.String')
    const again = new ProfilerService(stubBackend(stub), data)
    expect((await again.heapList()).map((snapshot) => snapshot.id)).toEqual([a.snapshot.id, b.snapshot.id])
    expect((await again.heapDiff(a.snapshot.id, b.snapshot.id)).ok).toBe(true)
  })
})
