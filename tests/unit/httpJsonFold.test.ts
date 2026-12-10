import { describe, expect, it } from 'vitest'
import { buildJson, containerPaths, countMatches, foldedAtDepth, prettyJson, queryPath, toggled, visibleRows } from '../../src/renderer/http/jsonFold'

const sample = { items: [{ id: 1, name: 'Sms' }, { id: 2, name: 'Ocr' }], page: 1, ok: true, none: null }

describe('JSON fold model', () => {
  it('lists every line of an unfolded document with closers and commas', () => {
    const rows = visibleRows(buildJson(sample), new Set())
    expect(rows.map((row) => `${row.depth}${row.key ?? ''}${row.text}${row.comma ? ',' : ''}`)).toEqual([
      '0{', '1items[', '2{', '3id1,', '3name"Sms"', '2},', '2{', '3id2,', '3name"Ocr"', '2}', '1],', '1page1,', '1oktrue,', '1nonenull', '0}'
    ])
  })

  it('collapses a folded node to one row that counts its children', () => {
    const root = buildJson(sample)
    const rows = visibleRows(root, new Set(['$.items']))
    const items = rows.find((row) => row.path === '$.items')!
    expect(items).toMatchObject({ folded: true, foldable: true, count: 2, text: '[ … ]' })
    expect(rows).toHaveLength(6)
  })

  it('toggles a fold without changing the old set and folds to a depth', () => {
    const base = new Set<string>()
    expect(toggled(base, '$.items').has('$.items')).toBe(true)
    expect(base.size).toBe(0)
    expect(toggled(new Set(['$.items']), '$.items').size).toBe(0)
    const root = buildJson(sample)
    expect([...foldedAtDepth(root, 1)].sort()).toEqual(['$.items'].concat(containerPaths(root).filter((path) => path.startsWith('$.items['))).sort())
    expect(foldedAtDepth(root, 0).has('$')).toBe(true)
  })

  it('keeps empty containers on one row and not foldable', () => {
    const rows = visibleRows(buildJson({ a: [], b: {} }), new Set())
    expect(rows.filter((row) => row.key === 'a' || row.key === 'b').map((row) => [row.text, row.foldable])).toEqual([['[]', false], ['{}', false]])
  })

  it('answers $.path queries and rejects bad ones', () => {
    expect(queryPath(sample, '$.items[1].name')).toEqual({ found: true, value: 'Ocr' })
    expect(queryPath(sample, '$.page')).toEqual({ found: true, value: 1 })
    expect(queryPath(sample, '$.items[5]')).toEqual({ found: false })
    expect(queryPath(sample, 'items')).toEqual({ found: false })
    expect(queryPath(sample, '$.items[x]')).toEqual({ found: false })
  })

  it('counts search hits case-insensitively and pretty prints valid JSON only', () => {
    expect(countMatches('Sms sms SMS', 'sms')).toBe(3)
    expect(countMatches('abc', '')).toBe(0)
    expect(prettyJson('{"a":1}')).toBe('{\n  "a": 1\n}')
    expect(prettyJson('nope')).toBeNull()
  })
})
