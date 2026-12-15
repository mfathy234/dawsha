import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { classifyFrame, parseSpeedscope, MAX_FLAME_NODES, type SpeedscopeFile } from '../../src/shared/speedscope'
import { frameTarget } from '../../src/main/profiler/sourceResolve'
import { capPayload } from '../../src/main/profiler/service'

const fixture = (name: string): string => readFileSync(join(__dirname, 'fixtures', 'profiler', name), 'utf8')
const trace = JSON.parse(fixture('trace.speedscope.json')) as SpeedscopeFile

describe('speedscope parser', () => {
  it('merges evented and sampled threads into one tree with totals and self time in ms', async () => {
    const flame = await parseSpeedscope(trace)
    expect(flame.threads).toBe(2)
    expect(flame.totalMs).toBe(130)
    const byName = (name: string) => flame.rows.find((row) => flame.names[row[0]] === name)!
    const controller = byName('Shop.Api.Controllers.OrdersController.Get(Guid)')
    expect(controller[2]).toBe(130)
    expect(controller[3]).toBe(20)
    expect(byName('Shop.Orders.OrderService.Load(Guid)')[2]).toBe(80)
    expect(byName('Shop.Orders.OrderService.Load(Guid)')[3]).toBe(40)
    expect(byName('Npgsql.NpgsqlCommand.ExecuteReader()')[3]).toBe(40)
    expect(flame.truncated).toBe(false)
    flame.rows.forEach((row, index) => expect(row[4]).toBeLessThan(index))
  })

  it('classifies frames by kind', () => {
    expect(classifyFrame('Shop.Orders.OrderService.Load')).toBe(0)
    expect(classifyFrame('System.Text.Json.JsonSerializer.Serialize()')).toBe(1)
    expect(classifyFrame('Npgsql.NpgsqlCommand.ExecuteReader()')).toBe(2)
    expect(classifyFrame('Microsoft.EntityFrameworkCore.Query.Execute()')).toBe(2)
    expect(classifyFrame('libcoreclr!JIT_New')).toBe(3)
  })

  it('lists hot spots by self time and counts recursion once in total', async () => {
    const recursive: SpeedscopeFile = { shared: { frames: [{ name: 'App.Walk' }] }, profiles: [{ type: 'sampled', unit: 'milliseconds', samples: [[0, 0, 0]], weights: [30] }] }
    const hot = (await parseSpeedscope(recursive)).hot
    expect(hot).toEqual([{ name: 'App.Walk', kind: 0, self: 30, total: 30 }])
    const flame = await parseSpeedscope(trace)
    expect(flame.hot[0]).toMatchObject({ name: 'Shop.Orders.OrderService.Load(Guid)', self: 40 })
    expect(flame.hot.find((spot) => spot.name.startsWith('Npgsql'))?.kind).toBe(2)
  })

  it('folds small branches under the node cap and says so', async () => {
    const frames = Array.from({ length: 30000 }, (_, i) => ({ name: `App.Type.Method${i}` }))
    const samples = frames.map((_, i) => [0, i])
    const big: SpeedscopeFile = { shared: { frames }, profiles: [{ type: 'sampled', unit: 'milliseconds', samples, weights: frames.map((_, i) => 1 + (i % 50)) }] }
    const flame = await parseSpeedscope(big)
    expect(flame.truncated).toBe(true)
    expect(flame.rows.length).toBeLessThanOrEqual(MAX_FLAME_NODES)
    expect(flame.rows[0][2]).toBeGreaterThan(0)
    flame.rows.forEach((row, index) => { if (index > 0) expect(row[4]).toBeLessThan(index) })
  })

  it('keeps the IPC payload under its limit', async () => {
    const flame = await parseSpeedscope(trace)
    const long = { ...flame, rows: Array.from({ length: 5000 }, (_, i) => [1, 0, 5000 - i, 1, i === 0 ? -1 : 0] as [number, 0, number, number, number]) }
    const capped = capPayload(long, 20000)
    expect(JSON.stringify(capped).length).toBeLessThanOrEqual(20000 * 1.2)
    expect(capped.truncated).toBe(true)
  })

  it('finds the class and method of a managed frame', () => {
    expect(frameTarget('Shop.Api!Shop.Orders.OrderService.Load(Guid)')).toEqual({ type: 'OrderService', method: 'Load' })
    expect(frameTarget('UNMANAGED_CODE_TIME')).toBeNull()
  })
})
