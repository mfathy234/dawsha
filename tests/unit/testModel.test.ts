import { describe, expect, it } from 'vitest'
import { TestModel } from '../../src/renderer/files/testing/testModel'
import type { TestCase } from '../../src/shared/testingIpc'

const case1: TestCase = { id: 'Shop.OrdersTests.Get', framework: 'dotnet', name: 'Get', group: 'OrdersTests', file: 'tests/OrdersTests.cs', line: 5, project: 'Shop.Tests' }
const case2: TestCase = { ...case1, id: 'Shop.OrdersTests.Post', name: 'Post', line: 9 }
const source = 'namespace Shop;\npublic class OrdersTests\n{\n    [Fact]\n    public void Get() { }\n\n    [Fact]\n    public void Extra() { }\n}\n'

describe('TestModel', () => {
  it('shows scanned tests at once and lets the runner list replace the same rows', () => {
    const model = new TestModel()
    model.setScanned('tests/OrdersTests.cs', source)
    expect(model.tests().map((t) => t.id)).toEqual(['Shop.OrdersTests.Get', 'Shop.OrdersTests.Extra'])
    model.setAuthoritative([case1, case2])
    expect(model.tests().map((t) => t.id).sort()).toEqual(['Shop.OrdersTests.Extra', 'Shop.OrdersTests.Get', 'Shop.OrdersTests.Post'])
  })

  it('rolls statuses up, worst first, and counts a summary', () => {
    const model = new TestModel()
    model.setAuthoritative([case1, case2])
    model.applyResults([{ id: case1.id, outcome: 'pass', ms: 10 }, { id: case2.id, outcome: 'fail', ms: 30, message: 'x' }])
    const [root] = model.tree()
    expect(root.status).toBe('fail')
    expect(root.label).toBe('Shop.Tests (C#)')
    expect(model.summary()).toMatchObject({ pass: 1, fail: 1, skip: 0, ms: 40 })
    expect(model.failedIds()).toEqual([case2.id])
  })

  it('queues ids for a run, clears them after, and keeps the earlier results', () => {
    const model = new TestModel()
    model.setAuthoritative([case1, case2])
    model.applyResults([{ id: case1.id, outcome: 'pass', ms: 1 }])
    model.begin('r', [case1.id, case2.id])
    expect(model.statusOf(case1.id)).toBe('queued')
    model.applyResults([{ id: case1.id, outcome: 'fail', ms: 2 }])
    expect(model.statusOf(case1.id)).toBe('fail')
    model.finish()
    expect(model.statusOf(case2.id)).toBe('none')
    expect(model.running).toBe(false)
  })

  it('filters by name, and resolves whole files', () => {
    const model = new TestModel()
    model.setAuthoritative([case1, case2])
    expect(model.tree('post')[0].children[0].children.map((n) => n.label)).toEqual(['Post'])
    expect(model.tree('nothing')).toEqual([])
    expect(model.resolve([case1.id]).wholeFiles).toEqual([])
    expect(model.resolve([case1.id, case2.id]).wholeFiles).toEqual(['tests/OrdersTests.cs'])
    expect(model.idsInFile('tests/OrdersTests.cs')).toHaveLength(2)
  })
})
