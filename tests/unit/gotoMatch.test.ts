import { describe, expect, it } from 'vitest'
import { letterMask, matchText, mergeRanges } from '../../src/shared/goto/match'

const hit = (query: string, text: string) => matchText(query, text)

describe('CamelHumps matching', () => {
  it('finds a name by the capitals of its words', () => {
    expect(hit('OC', 'OrdersController')).not.toBeNull()
    expect(hit('oCtrl', 'OrdersController')).not.toBeNull()
    expect(hit('OC', 'OrdersController')!.indexes).toEqual([0, 6])
  })

  it('highlights the humps, not the first letters it could use', () => {
    expect(hit('oc', 'OrdersController')!.indexes).toEqual([0, 6])
    expect(hit('ctrl', 'OrdersController')!.indexes).toEqual([6, 9, 10, 12])
  })

  it('needs an uppercase query letter to match an uppercase letter', () => {
    expect(hit('OC', 'orderscontroller')).toBeNull()
    expect(hit('Ctrl', 'orders_controller')).toBeNull()
  })

  it('matches a subsequence and rejects letters that are not there', () => {
    expect(hit('ordctrl', 'OrdersController')).not.toBeNull()
    expect(hit('xyz', 'OrdersController')).toBeNull()
    expect(hit('ordersz', 'OrdersController')).toBeNull()
  })

  it('treats separators and digits as word starts', () => {
    expect(hit('gt', 'get_total')!.indexes).toEqual([0, 4])
    expect(hit('v2', 'view2')!.indexes).toEqual([0, 4])
    expect(hit('gt', 'get-total.ts')!.indexes).toEqual([0, 4])
  })

  it('ranks word starts above scattered letters, and prefixes and exact names first', () => {
    const humps = hit('oc', 'OrdersController')!.score
    const scattered = hit('oc', 'Rocket')!.score
    expect(humps).toBeGreaterThan(scattered)
    expect(hit('orders', 'Orders')!.score).toBeGreaterThan(hit('orders', 'MyOrders')!.score)
    expect(hit('orders', 'Orders')!.score).toBeGreaterThan(hit('orders', 'OrdersController')!.score)
  })

  it('prefers consecutive letters', () => {
    expect(hit('ord', 'Ordinary')!.score).toBeGreaterThan(hit('ord', 'OldRoad')!.score)
  })

  it('ignores spaces in the query and matches everything for an empty one', () => {
    expect(hit('o c', 'OrdersController')!.indexes).toEqual([0, 6])
    expect(hit('', 'Anything')).toEqual({ score: 0, indexes: [] })
  })

  it('handles long texts and queries without throwing', () => {
    expect(hit('a'.repeat(100), 'a'.repeat(50))).toBeNull()
    expect(hit('ab', `${'x'.repeat(200)}ab`)).not.toBeNull()
  })

  it('builds a letter mask that never drops a matching name', () => {
    const q = letterMask('oc')
    expect(letterMask('OrdersController') & q).toBe(q)
    expect(letterMask('xyz') & q).not.toBe(q)
  })

  it('merges indexes into ranges', () => {
    expect(mergeRanges([0, 1, 2, 6, 8, 9])).toEqual([[0, 3], [6, 7], [8, 10]])
    expect(mergeRanges([])).toEqual([])
  })
})
