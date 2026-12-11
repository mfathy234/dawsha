import { describe, expect, it } from 'vitest'
import { lineDiff, type LineChange } from '../../src/main/devops/lineDiff'
import { textPatch } from '../../src/main/devops/textPatch'

const apply = (a: readonly string[], b: readonly string[], changes: LineChange[]): string[] => {
  const out: string[] = []
  let cursor = 0
  for (const change of changes) {
    out.push(...a.slice(cursor, change.fromA), ...b.slice(change.fromB, change.toB))
    cursor = change.toA
  }
  return [...out, ...a.slice(cursor)]
}

const edits = (changes: LineChange[]): number => changes.reduce((sum, c) => sum + (c.toA - c.fromA) + (c.toB - c.fromB), 0)

/** Length of the longest common subsequence: a minimal diff removes and adds exactly the rest. */
const lcs = (a: readonly string[], b: readonly string[]): number => {
  const row = new Array<number>(b.length + 1).fill(0)
  for (const line of a) {
    let diagonal = 0
    for (let j = 1; j <= b.length; j++) {
      const above = row[j]
      row[j] = line === b[j - 1] ? diagonal + 1 : Math.max(row[j], row[j - 1])
      diagonal = above
    }
  }
  return row[b.length]
}

describe('lineDiff', () => {
  it('finds nothing for equal texts and whole ranges for one-sided ones', () => {
    expect(lineDiff(['a', 'b'], ['a', 'b'])).toEqual([])
    expect(lineDiff([], ['a', 'b'])).toEqual([{ fromA: 0, toA: 0, fromB: 0, toB: 2 }])
    expect(lineDiff(['a', 'b'], [])).toEqual([{ fromA: 0, toA: 2, fromB: 0, toB: 0 }])
  })

  it('reports a replaced line as one range', () => {
    expect(lineDiff(['a', 'b', 'c'], ['a', 'x', 'c'])).toEqual([{ fromA: 1, toA: 2, fromB: 1, toB: 2 }])
  })

  it('rebuilds the new text with a minimal number of edits for random inputs', () => {
    let seed = 7
    const random = (limit: number): number => {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff
      return seed % limit
    }
    for (let round = 0; round < 400; round++) {
      const a = Array.from({ length: random(30) }, () => 'abcdef'[random(6)])
      const b = a.filter(() => random(5) > 0).flatMap(line => (random(6) === 0 ? [line, 'abcdefg'[random(7)]] : [line]))
      const changes = lineDiff(a, b)!
      expect(apply(a, b, changes)).toEqual(b)
      expect(edits(changes)).toBe(a.length + b.length - 2 * lcs(a, b))
      for (let i = 1; i < changes.length; i++) expect(changes[i].fromA).toBeGreaterThan(changes[i - 1].toA - 1)
    }
  })

  it('gives up past the edit limit instead of working on a huge rewrite', () => {
    const a = Array.from({ length: 200 }, (_, i) => `a${i}`)
    const b = Array.from({ length: 200 }, (_, i) => `b${i}`)
    expect(lineDiff(a, b, 50)).toBeNull()
    expect(lineDiff(a, b)).toEqual([{ fromA: 0, toA: 200, fromB: 0, toB: 200 }])
  })
})

describe('textPatch', () => {
  it('writes numbered hunks with three lines of context', () => {
    const before = ['l1', 'l2', 'l3', 'l4', 'l5', 'l6', 'l7', 'l8', 'l9', 'l10'].join('\n')
    const after = before.replace('l5', 'L5')
    expect(textPatch(before, after)).toBe('@@ -2,7 +2,7 @@\n l2\n l3\n l4\n-l5\n+L5\n l6\n l7\n l8')
  })

  it('returns nothing when the files are the same', () => {
    expect(textPatch('a\nb\n', 'a\nb\n')).toBe('')
  })
})
