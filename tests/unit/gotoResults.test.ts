import { describe, expect, it } from 'vitest'
import { GotoIndex, fileItems, type GotoItem } from '../../src/shared/goto/index'
import { buildGroups } from '../../src/shared/goto/results'
import { parseQuery } from '../../src/shared/goto/query'

const type = (name: string): GotoItem => ({ id: `type:${name}`, kind: 'type', name, detail: 'Shop' })
const symbol = (name: string): GotoItem => ({ id: `symbol:${name}`, kind: 'symbol', name, detail: 'OrdersController' })
const command = (name: string): GotoItem => ({ id: `command:${name}`, kind: 'command', name, detail: 'Actions' })

function sample(): GotoIndex {
  const index = new GotoIndex()
  index.set('file', fileItems(['src/OrdersController.cs', 'src/Other.cs']))
  index.add([type('OrdersController'), type('OrderCache'), symbol('GetOrders'), symbol('GetTotal'), command('Go to Definition'), command('Open Terminal')])
  return index
}

describe('Go to Everything results', () => {
  it('groups a search on the All tab by kind with small limits', () => {
    const groups = buildGroups(sample(), parseQuery('OC', 'all'), [], {})
    expect(groups.map((group) => group.id)).toEqual(['type', 'file'])
    expect(groups[0].hits.map((hit) => hit.item.name)).toContain('OrdersController')
    expect(groups[0].title).toBe('Types')
  })

  it('shows recents first when nothing is typed', () => {
    const recents = [command('Open Terminal'), type('OrdersController')]
    const groups = buildGroups(sample(), parseQuery('', 'all'), recents, {})
    expect(groups).toHaveLength(1)
    expect(groups[0]).toMatchObject({ id: 'recent', title: 'Recent' })
    expect(groups[0].hits.map((hit) => hit.item.name)).toEqual(['Open Terminal', 'OrdersController'])
  })

  it('searches one kind with a prefix and a higher limit', () => {
    const groups = buildGroups(sample(), parseQuery('#Get', 'all'), [], {})
    expect(groups.map((group) => group.id)).toEqual(['symbol'])
    expect(groups[0].hits.map((hit) => hit.item.name).sort()).toEqual(['GetOrders', 'GetTotal'])
  })

  it('lists a kind in index order for an empty query on a tab', () => {
    const groups = buildGroups(sample(), parseQuery('', 'commands'), [], {})
    expect(groups[0].hits.map((hit) => hit.item.name)).toEqual(['Go to Definition', 'Open Terminal'])
  })

  it('passes key hints to the group', () => {
    const groups = buildGroups(sample(), parseQuery('/oc', 'all'), [], { file: 'Ctrl+Shift+T' })
    expect(groups[0]).toMatchObject({ id: 'file', hint: 'Ctrl+Shift+T' })
  })

  it('returns no groups for a line target', () => {
    expect(buildGroups(sample(), parseQuery(':26', 'all'), [], {})).toEqual([])
  })
})
