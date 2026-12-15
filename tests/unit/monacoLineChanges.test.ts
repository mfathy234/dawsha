import { describe, expect, it } from 'vitest'
import { buildHunks } from '../../src/renderer/files/changeHunks'
import { addedLinesOf, toLineChanges } from '../../src/renderer/files/monaco/lineChanges'

describe('Monaco line changes', () => {
  const base = ['a', 'b', 'c', 'd', 'e']

  it('maps a replaced line', () => {
    const changes = [{ originalStartLineNumber: 2, originalEndLineNumber: 2, modifiedStartLineNumber: 2, modifiedEndLineNumber: 2 }]
    expect(toLineChanges(changes)).toEqual([{ baseStart: 1, baseEnd: 2, curStart: 1, curEnd: 2 }])
    const cur = ['a', 'B', 'c', 'd', 'e']
    expect(buildHunks(base, cur, toLineChanges(changes), '\n')).toHaveLength(1)
  })

  it('maps an insertion after a line, and one at the top', () => {
    expect(toLineChanges([{ originalStartLineNumber: 2, originalEndLineNumber: 0, modifiedStartLineNumber: 3, modifiedEndLineNumber: 4 }])).toEqual([{ baseStart: 2, baseEnd: 2, curStart: 2, curEnd: 4 }])
    expect(toLineChanges([{ originalStartLineNumber: 0, originalEndLineNumber: 0, modifiedStartLineNumber: 1, modifiedEndLineNumber: 1 }])).toEqual([{ baseStart: 0, baseEnd: 0, curStart: 0, curEnd: 1 }])
  })

  it('maps a deletion', () => {
    const changes = [{ originalStartLineNumber: 3, originalEndLineNumber: 4, modifiedStartLineNumber: 2, modifiedEndLineNumber: 0 }]
    expect(toLineChanges(changes)).toEqual([{ baseStart: 2, baseEnd: 4, curStart: 2, curEnd: 2 }])
    const hunks = buildHunks(base, ['a', 'b', 'e'], toLineChanges(changes), '\n')
    expect(hunks).toHaveLength(1)
    expect(hunks[0].removed).toBe(2)
  })

  it('lists the added lines and leaves deletions out', () => {
    expect(addedLinesOf([
      { originalStartLineNumber: 1, originalEndLineNumber: 1, modifiedStartLineNumber: 1, modifiedEndLineNumber: 2 },
      { originalStartLineNumber: 4, originalEndLineNumber: 4, modifiedStartLineNumber: 5, modifiedEndLineNumber: 0 }
    ])).toEqual([1, 2])
  })
})
