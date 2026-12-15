import { describe, expect, it } from 'vitest'
import { GotoIndex, fileItems, type GotoItem } from '../../src/shared/goto/index'

const type = (name: string, detail = 'Shop.Orders'): GotoItem => ({ id: `type:${name}`, kind: 'type', name, detail })
const names = (hits: Array<{ item: GotoItem }>): string[] => hits.map((hit) => hit.item.name)

describe('Go to Everything index', () => {
  it('finds a type by its capitals, with the letters to highlight', () => {
    const index = new GotoIndex()
    index.add([type('OrdersController'), type('OrderCache'), type('Odometer')])
    const hits = index.search('type', 'OC', 10)
    expect(names(hits)).toEqual(['OrderCache', 'OrdersController'].sort((a, b) => names(hits).indexOf(a) - names(hits).indexOf(b)))
    expect(names(hits)).toContain('OrdersController')
    expect(names(hits)).not.toContain('Odometer')
    const found = hits.find((hit) => hit.item.name === 'OrdersController')!
    expect(found.nameRanges).toEqual([[0, 1], [6, 7]])
  })

  it('ranks the exact and prefix names first and honours the limit', () => {
    const index = new GotoIndex()
    index.add([type('MyOrders'), type('Orders'), type('OrdersController'), type('Reorders')])
    const hits = index.search('type', 'orders', 2)
    expect(names(hits)).toEqual(['Orders', 'OrdersController'])
  })

  it('replaces an item that is added again and removes by id', () => {
    const index = new GotoIndex()
    index.add([type('Alpha'), type('Beta')])
    index.add([{ ...type('Alpha'), detail: 'Other' }])
    expect(index.size('type')).toBe(2)
    expect(index.search('type', 'alpha', 5)[0].item.detail).toBe('Other')
    index.remove(['type:Alpha'])
    expect(names(index.search('type', 'a', 5))).toEqual(['Beta'])
    expect(index.size('type')).toBe(1)
  })

  it('patches a kind to a new list, touching only what changed', () => {
    const index = new GotoIndex()
    index.set('file', fileItems(['src/a.ts', 'src/b.ts', 'README.md']))
    const result = index.sync('file', fileItems(['src/a.ts', 'src/c.ts', 'README.md']))
    expect(result).toEqual({ added: 1, removed: 1 })
    expect(names(index.search('file', 'c', 5))).toEqual(['c.ts'])
    expect(index.search('file', 'b', 5)).toEqual([])
  })

  it('matches a file by its path when the name does not match', () => {
    const index = new GotoIndex()
    index.set('file', fileItems(['src/orders/index.ts', 'src/users/index.ts']))
    const hits = index.search('file', 'ordersindex', 5)
    expect(hits.map((hit) => hit.item.id)).toEqual(['file:src/orders/index.ts'])
    expect(hits[0].detailRanges.length).toBeGreaterThan(0)
  })

  it('splits a file into its name and folder', () => {
    const [item] = fileItems(['src/orders/OrdersController.cs'])
    expect(item).toMatchObject({ id: 'file:src/orders/OrdersController.cs', kind: 'file', name: 'OrdersController.cs', detail: 'src/orders' })
  })

  it('returns nothing for an empty query and for a query that is too long', () => {
    const index = new GotoIndex()
    index.add([type('Alpha')])
    expect(index.search('type', '', 5)).toEqual([])
    expect(index.search('type', 'a'.repeat(80), 5)).toEqual([])
  })
})
