import { describe, expect, it } from 'vitest'
import { followEdit } from '../../src/renderer/files/debug/breakpointFollow'

const bp = (line: number) => ({ line, enabled: true })
const text = (...lines: string[]): string[] => lines

describe('breakpoints following edits', () => {
  const before = text('a', 'b', 'c', 'd', 'e')

  it('moves a breakpoint down when lines are inserted above it', () => {
    expect(followEdit(before, text('x', 'y', ...before), [bp(3)])).toEqual([bp(5)])
  })

  it('moves it up when lines above are deleted and keeps those above the edit', () => {
    expect(followEdit(before, text('c', 'd', 'e'), [bp(4)])).toEqual([bp(2)])
    expect(followEdit(before, text('a', 'b', 'c', 'd', 'e', 'f'), [bp(2)])).toEqual([bp(2)])
  })

  it('drops a breakpoint on a deleted line', () => {
    expect(followEdit(before, text('a', 'b', 'd', 'e'), [bp(3), bp(4)])).toEqual([bp(3)])
  })

  it('keeps the breakpoint on a line that was edited in place and carries its condition', () => {
    expect(followEdit(before, text('a', 'b', 'c changed', 'd', 'e'), [{ line: 3, enabled: true, condition: 'x > 1' }])).toEqual([{ line: 3, enabled: true, condition: 'x > 1' }])
  })

  it('follows a line that moved inside a block that was rewritten', () => {
    expect(followEdit(text('a', 'b', 'c', 'z'), text('a', 'new', 'b', 'c', 'z'), [bp(3)])).toEqual([bp(4)])
  })

  it('changes nothing when the text is the same', () => {
    expect(followEdit(before, [...before], [bp(2), bp(5)])).toEqual([bp(2), bp(5)])
  })
})
