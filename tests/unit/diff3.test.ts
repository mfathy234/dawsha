import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { allResolved, conflictCount, diff3Merge, mergedText } from '../../src/shared/diff3'
import { diffLines, diffHunks } from '../../src/shared/lineDiff'
import { hasConflictMarkers, parseConflictMarkers, resolveMarker } from '../../src/shared/conflictMarkers'

const fixture = (name: string): string => {
  const text = readFileSync(join(__dirname, 'fixtures', 'diff3', name), 'utf8').replace(/\r\n/g, '\n')
  return name.startsWith('crlf-') ? text.replace(/\n/g, '\r\n') : text
}
const merge = (name: string) => diff3Merge(fixture(`${name}-base.txt`), fixture(`${name}-mine.txt`), fixture(`${name}-theirs.txt`))

describe('line diff', () => {
  it('marks added, removed and unchanged lines', () => {
    expect(diffLines(['a', 'b', 'c'], ['a', 'c', 'd']).map((op) => op.type)).toEqual(['same', 'del', 'same', 'add'])
  })

  it('reports hunks as replacements of base ranges', () => {
    expect(diffHunks(['a', 'b', 'c'], ['a', 'X', 'Y', 'c'])).toEqual([{ start: 1, end: 2, lines: ['X', 'Y'] }])
    expect(diffHunks(['a'], ['a'])).toEqual([])
    expect(diffHunks([], ['a'])).toEqual([{ start: 0, end: 0, lines: ['a'] }])
  })

  it('does not hang on two very different large inputs', () => {
    const a = Array.from({ length: 5000 }, (_, i) => `a${i}`)
    const b = Array.from({ length: 5000 }, (_, i) => `b${i}`)
    expect(diffHunks(a, b)).toEqual([{ start: 0, end: 5000, lines: b }])
  })
})

describe('diff3', () => {
  it('merges changes in different places without a conflict', () => {
    const result = merge('clean')
    expect(conflictCount(result.chunks)).toBe(0)
    expect(mergedText(result, [])).toBe(fixture('clean-expected.txt'))
  })

  it('reports overlapping different edits as one conflict with all three sides', () => {
    const result = merge('conflict')
    expect(result.chunks).toEqual([
      { type: 'ok', lines: ['one'] },
      { type: 'conflict', base: ['two'], mine: ['TWO mine'], theirs: ['two theirs'] },
      { type: 'ok', lines: ['three', ''] }
    ])
  })

  it('applies the same edit made on both sides once', () => {
    const result = diff3Merge('a\nb\n', 'a\nB\n', 'a\nB\n')
    expect(conflictCount(result.chunks)).toBe(0)
    expect(mergedText(result, [])).toBe('a\nB\n')
  })

  it('takes the only side that changed', () => {
    expect(mergedText(diff3Merge('a\nb\n', 'a\nb\n', 'a\nb\nc\n'), [])).toBe('a\nb\nc\n')
    expect(mergedText(diff3Merge('a\nb\n', 'X\na\nb\n', 'a\nb\n'), [])).toBe('X\na\nb\n')
  })

  it('treats deleting a line on one side and editing it on the other as a conflict', () => {
    const result = diff3Merge('a\nb\nc', 'a\nc', 'a\nB\nc')
    expect(result.chunks[1]).toEqual({ type: 'conflict', base: ['b'], mine: [], theirs: ['B'] })
  })

  it('resolves each conflict by choice and keeps the unresolved ones marked', () => {
    const result = merge('conflict')
    expect(mergedText(result, ['mine'])).toBe('one\nTWO mine\nthree\n')
    expect(mergedText(result, ['theirs'])).toBe('one\ntwo theirs\nthree\n')
    expect(mergedText(result, ['both'])).toBe('one\nTWO mine\ntwo theirs\nthree\n')
    expect(mergedText(result, ['base'])).toBe(fixture('conflict-base.txt'))
    expect(mergedText(result, [null])).toContain('<<<<<<< mine')
    expect(allResolved(result, [null])).toBe(false)
    expect(allResolved(result, ['mine'])).toBe(true)
  })

  it('keeps the file line endings', () => {
    const result = merge('crlf')
    expect(result.eol).toBe('\r\n')
    expect(mergedText(result, [])).toBe('x\r\nY\r\nz\r\nW\r\n')
  })

  it('handles two conflicts apart from each other', () => {
    const base = ['1', 'a', '2', '3', '4', 'b', '5'].join('\n')
    const mine = ['1', 'A1', '2', '3', '4', 'B1', '5'].join('\n')
    const theirs = ['1', 'A2', '2', '3', '4', 'B2', '5'].join('\n')
    const result = diff3Merge(base, mine, theirs)
    expect(conflictCount(result.chunks)).toBe(2)
    expect(mergedText(result, ['mine', 'theirs'])).toBe(['1', 'A1', '2', '3', '4', 'B2', '5'].join('\n'))
  })
})

describe('git conflict markers', () => {
  const text = ['top', '<<<<<<< HEAD', 'ours 1', 'ours 2', '=======', 'theirs 1', '>>>>>>> feature', 'bottom'].join('\n')

  it('finds a conflict with 1-based marker lines', () => {
    expect(hasConflictMarkers(text)).toBe(true)
    expect(parseConflictMarkers(text)).toEqual([{ start: 2, middle: 5, end: 7, ours: ['ours 1', 'ours 2'], theirs: ['theirs 1'] }])
  })

  it('reads the base section of a diff3 style conflict', () => {
    const found = parseConflictMarkers(['<<<<<<< a', 'x', '||||||| base', 'o', '=======', 'y', '>>>>>>> b'].join('\n'))
    expect(found[0]).toMatchObject({ ours: ['x'], base: ['o'], theirs: ['y'] })
  })

  it('replaces the conflict with the chosen side', () => {
    const [conflict] = parseConflictMarkers(text)
    expect(resolveMarker(text, conflict, 'ours')).toBe('top\nours 1\nours 2\nbottom')
    expect(resolveMarker(text, conflict, 'theirs')).toBe('top\ntheirs 1\nbottom')
    expect(resolveMarker(text, conflict, 'both')).toBe('top\nours 1\nours 2\ntheirs 1\nbottom')
  })

  it('ignores text without markers or with an unclosed one', () => {
    expect(parseConflictMarkers('plain')).toEqual([])
    expect(parseConflictMarkers('<<<<<<< a\nx\n>>>>>>> b')).toEqual([])
  })
})
