import { describe, expect, it } from 'vitest'
import { MAX_DIFF_ROWS, MAX_JSON_BYTES, describeJsonError, diffJson, diffJsonLimited, runJsonJob, showValue, formatJson, minifyJson, parseJson, positionOf, summariseChanges } from '../../src/shared/jsonTools'

describe('positionOf', () => {
  it('turns an offset into a line and column', () => {
    expect(positionOf('ab\ncd', 0)).toEqual({ line: 1, column: 1 })
    expect(positionOf('ab\ncd', 4)).toEqual({ line: 2, column: 2 })
    expect(positionOf('ab', 99)).toEqual({ line: 1, column: 3 })
  })
})

describe('parseJson', () => {
  it('parses valid JSON', () => {
    expect(parseJson('{"a":[1,2]}')).toEqual({ ok: true, value: { a: [1, 2] } })
  })

  it('reports the line and column of a syntax error', () => {
    const result = parseJson('{\n  "a": 1,\n  "b": ,\n}')
    expect(result.ok).toBe(false)
    if (!result.ok) {
      expect(result.line).toBe(3)
      expect(result.column).toBe(8)
      expect(describeJsonError(result)).toMatch(/^Line 3, column 8: /)
      expect(result.message).not.toMatch(/position|line \d/)
    }
  })

  it('names the common mistakes', () => {
    expect(parseJson('{"a": 1,}')).toMatchObject({ ok: false, line: 1, column: 9, message: expect.stringContaining('property name') })
    expect(parseJson("{'a': 1}")).toMatchObject({ ok: false, line: 1, column: 2 })
    expect(parseJson('[1 2]')).toMatchObject({ ok: false, line: 1, column: 4 })
    expect(parseJson('{"a": "x\ny"}')).toMatchObject({ ok: false, line: 1, column: 9 })
    expect(parseJson('{"a": 1} x')).toMatchObject({ ok: false, line: 1, column: 10 })
  })

  it('points past the end for a truncated document', () => {
    const result = parseJson('{\n  "a": 1')
    expect(result).toMatchObject({ ok: false, line: 2 })
  })

  it('treats empty text as a message, not a crash', () => {
    expect(parseJson('  ')).toMatchObject({ ok: false, line: 1, column: 1 })
  })
})

describe('format and minify', () => {
  it('formats with two spaces and minifies', () => {
    expect(formatJson('{"a":[1,{"b":2}]}')).toEqual({ ok: true, text: '{\n  "a": [\n    1,\n    {\n      "b": 2\n    }\n  ]\n}' })
    expect(minifyJson('{\n "a": [1, 2]\n}')).toEqual({ ok: true, text: '{"a":[1,2]}' })
  })

  it('returns the error for invalid input', () => {
    expect(formatJson('{')).toMatchObject({ ok: false })
    expect(minifyJson('nope')).toMatchObject({ ok: false })
  })
})

describe('diffJson', () => {
  it('finds changed, added and removed values by path', () => {
    const a = { id: 1, status: 'Pending', total: 79, items: ['Lamp', 'Desk mat'], gone: true, nested: { x: 1 } }
    const b = { id: 1, status: 'Paid', total: 84, items: ['Lamp', 'Desk mat', 'Pen'], extra: null, nested: { x: 2 } }
    expect(diffJson(a, b)).toEqual([
      { path: 'status', kind: 'changed', before: 'Pending', after: 'Paid' },
      { path: 'total', kind: 'changed', before: 79, after: 84 },
      { path: '[2]'.replace('[2]', 'items[2]'), kind: 'added', after: 'Pen' },
      { path: 'gone', kind: 'removed', before: true },
      { path: 'nested.x', kind: 'changed', before: 1, after: 2 },
      { path: 'extra', kind: 'added', after: null }
    ].sort((x, y) => order(x.path) - order(y.path)))
  })

  it('quotes keys that are not identifiers', () => {
    expect(diffJson({ 'a b': 1 }, { 'a b': 2 })).toEqual([{ path: '["a b"]', kind: 'changed', before: 1, after: 2 }])
  })

  it('treats a type change as one change and equal documents as none', () => {
    expect(diffJson({ a: [1] }, { a: { 0: 1 } })).toEqual([{ path: 'a', kind: 'changed', before: [1], after: { 0: 1 } }])
    expect(diffJson({ a: [1, { b: null }] }, { a: [1, { b: null }] })).toEqual([])
    expect(diffJson(1, 2)).toEqual([{ path: '$', kind: 'changed', before: 1, after: 2 }])
  })

  it('does not mistake NaN-like edge values for changes', () => {
    expect(diffJson({ a: 0 }, { a: -0 })).toHaveLength(1)
  })

  it('summarises', () => {
    expect(summariseChanges([])).toBe('The documents match.')
    expect(summariseChanges(diffJson({ a: 1, b: 1 }, { a: 2, c: 1 }))).toBe('1 changed, 1 added, 1 removed')
  })
})

function order(path: string): number {
  return ['status', 'total', 'items[2]', 'gone', 'nested.x', 'extra'].indexOf(path)
}

describe('large documents', () => {
  it('caps the diff rows and says so', () => {
    const a = Object.fromEntries(Array.from({ length: MAX_DIFF_ROWS + 50 }, (_, i) => [`k${i}`, i]))
    const b = Object.fromEntries(Array.from({ length: MAX_DIFF_ROWS + 50 }, (_, i) => [`k${i}`, i + 1]))
    const result = diffJsonLimited(a, b)
    expect(result.changes).toHaveLength(MAX_DIFF_ROWS)
    expect(result.truncated).toBe(true)
    expect(diffJsonLimited(a, a)).toEqual({ changes: [], truncated: false })
  })

  it('skips equal subtrees whatever the key order', () => {
    expect(diffJson({ a: { x: 1, y: [1, { z: 2 }] }, b: 1 }, { b: 2, a: { y: [1, { z: 2 }], x: 1 } })).toEqual([{ path: 'b', kind: 'changed', before: 1, after: 2 }])
  })

  it('runs format, minify and diff jobs, and reports which side is invalid', () => {
    expect(runJsonJob({ op: 'format', text: '{"a":1}' })).toEqual({ ok: true, text: '{\n  "a": 1\n}' })
    expect(runJsonJob({ op: 'minify', text: '{ "a": 1 }' })).toEqual({ ok: true, text: '{"a":1}' })
    expect(runJsonJob({ op: 'diff', before: '{"a":1}', after: '{"a":2}' })).toMatchObject({ ok: true, diff: { changes: [{ path: 'a' }] } })
    expect(runJsonJob({ op: 'diff', before: '{"a":1}', after: '{"a":' })).toMatchObject({ ok: false, side: 'after', line: 1 })
    expect(runJsonJob({ op: 'format', text: 'x'.repeat(MAX_JSON_BYTES + 1) })).toMatchObject({ ok: false, message: expect.stringContaining('20 MB') })
  })

  it('cuts a long value for display', () => {
    expect(showValue('x'.repeat(500)).length).toBe(301)
    expect(showValue(undefined)).toBe('')
  })
})
