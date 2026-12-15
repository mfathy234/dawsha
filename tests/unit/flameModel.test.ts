import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { FlameModel } from '../../src/shared/flameModel'
import { parseSpeedscope, type SpeedscopeFile } from '../../src/shared/speedscope'

const trace = JSON.parse(readFileSync(join(__dirname, 'fixtures', 'profiler', 'trace.speedscope.json'), 'utf8')) as SpeedscopeFile

describe('flame model', () => {
  it('lays boxes out proportionally and drops the ones under the minimum width', async () => {
    const model = new FlameModel(await parseSpeedscope(trace))
    const boxes = model.layout(0, 1300, 1)
    expect(boxes[0]).toMatchObject({ node: 0, x: 0, w: 1300, depth: 0 })
    const load = boxes.find((box) => model.name(box.node).startsWith('Shop.Orders.OrderService'))!
    expect(load.w).toBeCloseTo(800)
    expect(load.depth).toBe(2)
    expect(model.layout(0, 1300, 300).every((box) => box.w >= 300 || box.node === 0)).toBe(true)
    expect(model.height(0)).toBe(4)
  })

  it('zooms into a subtree, searches by name and walks siblings', async () => {
    const model = new FlameModel(await parseSpeedscope(trace))
    const load = [...model.search('orderservice')][0]
    expect(model.layout(load, 100)[0]).toMatchObject({ node: load, w: 100 })
    expect(model.search('npgsql').size).toBe(1)
    expect(model.search('  ').size).toBe(0)
    const kids = model.children[model.children[0][0]]
    expect(model.sibling(kids[0], 1)).toBe(kids[1])
    expect(model.sibling(kids[0], -1)).toBeNull()
    expect(model.name(model.firstChild(model.children[0][0])!)).toContain('OrderService')
  })
})
