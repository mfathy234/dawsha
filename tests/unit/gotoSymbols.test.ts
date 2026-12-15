import { describe, expect, it } from 'vitest'
import { declarationItems, declarationRegexes, lspSymbolItems, projectPathFromUri } from '../../src/shared/goto/symbols'

describe('Go to Everything symbol sources', () => {
  it('turns a file uri into a path inside the project', () => {
    expect(projectPathFromUri('file:///home/me/shop/src/Orders.cs', '/home/me/shop')).toBe('src/Orders.cs')
    expect(projectPathFromUri('file:///c%3A/Users/me/shop/src/Orders.cs', 'C:\\Users\\me\\shop')).toBe('src/Orders.cs')
    expect(projectPathFromUri('file:///C:/Users/me/shop/src/Orders.cs', 'c:/Users/me/shop/')).toBe('src/Orders.cs')
    expect(projectPathFromUri('file:///elsewhere/Other.cs', '/home/me/shop')).toBeNull()
    expect(projectPathFromUri('untitled:1', '/home/me/shop')).toBeNull()
  })

  it('reads workspace symbols: types and members, skipping the rest', () => {
    const raw = [
      { name: 'OrdersController', kind: 5, containerName: 'Shop.Web', location: { uri: 'file:///p/src/OrdersController.cs', range: { start: { line: 7, character: 13 }, end: { line: 7, character: 29 } } } },
      { name: 'GetTotal', kind: 6, containerName: 'OrdersController', location: { uri: 'file:///p/src/OrdersController.cs', range: { start: { line: 25, character: 8 }, end: { line: 25, character: 16 } } } },
      { name: 'Shop.Web', kind: 3, location: { uri: 'file:///p/src/OrdersController.cs', range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } } } },
      { name: 'Outside', kind: 5, location: { uri: 'file:///q/Outside.cs', range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } } } },
      { name: 'Bare', kind: 12, location: { uri: 'file:///p/src/Bare.ts' } }
    ]
    const items = lspSymbolItems(raw, '/p', '')
    expect(items.map((item) => [item.kind, item.name, item.detail])).toEqual([
      ['type', 'OrdersController', 'Shop.Web · src/OrdersController.cs'],
      ['symbol', 'GetTotal', 'OrdersController · src/OrdersController.cs'],
      ['symbol', 'Bare', 'src/Bare.ts']
    ])
    expect(items[0].data).toMatchObject({ path: 'src/OrdersController.cs', line: 8, column: 14 })
    expect(items[2].data).toMatchObject({ path: 'src/Bare.ts', line: 1, column: 1 })
  })

  it('adds the project prefix to symbol paths', () => {
    const [item] = lspSymbolItems([{ name: 'A', kind: 5, location: { uri: 'file:///p/a.ts' } }], '/p', 'packages/web')
    expect(item.data).toMatchObject({ path: 'packages/web/a.ts' })
  })

  it('ignores anything that is not a symbol list', () => {
    expect(lspSymbolItems(null, '/p', '')).toEqual([])
    expect(lspSymbolItems({ nope: 1 }, '/p', '')).toEqual([])
    expect(lspSymbolItems([null, 3, {}], '/p', '')).toEqual([])
  })

  it('builds declaration patterns that accept the letters in order', () => {
    const [type, member] = declarationRegexes('OC')
    expect(new RegExp(type, 'i').test('public class OrdersController : Base')).toBe(true)
    expect(new RegExp(type, 'i').test('class Other')).toBe(false)
    expect(new RegExp(member, 'i').test('  public async Task<int> OpenCart(int id)')).toBe(true)
    expect(declarationRegexes('')).toEqual([])
    expect(declarationRegexes('a b')[0]).toContain('a')
    expect(declarationRegexes('gt')).toHaveLength(3)
  })

  it('reads declarations from matched lines', () => {
    const items = declarationItems([
      { path: 'src/Orders.cs', matches: [{ line: 8, text: 'public class OrdersController : Base' }, { line: 26, text: '    public decimal GetTotal(int id)' }, { line: 30, text: 'var x = 1;' }] },
      { path: 'src/store.ts', matches: [{ line: 2, text: 'export interface ThemeStore {' }, { line: 6, text: 'export function makeStore(): ThemeStore {' }] }
    ], 'pkg')
    expect(items.map((item) => [item.kind, item.name, (item.data as { path: string; line: number }).path, (item.data as { line: number }).line])).toEqual([
      ['type', 'OrdersController', 'pkg/src/Orders.cs', 8],
      ['symbol', 'GetTotal', 'pkg/src/Orders.cs', 26],
      ['type', 'ThemeStore', 'pkg/src/store.ts', 2],
      ['symbol', 'makeStore', 'pkg/src/store.ts', 6]
    ])
  })
})

describe('declarations without a modifier', () => {
  it('finds an indented method and ignores control flow', () => {
    const items = declarationItems([{ path: 'a.ts', matches: [{ line: 6, text: 'getTotal(id: number): number {' }, { line: 7, text: '    if (id) {' }, { line: 9, text: '  async load(): Promise<void> {' }] }], '')
    expect(items.map((item) => item.name)).toEqual(['getTotal', 'load'])
    const third = declarationRegexes('gt')[2]
    expect(new RegExp(third, 'i').test('  getTotal(id: number): number {')).toBe(true)
    expect(new RegExp(third, 'i').test('  const g = t(1)')).toBe(false)
  })
})
