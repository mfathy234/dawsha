import { describe, expect, it } from 'vitest'
import { capReply } from '../../src/main/lsp/limits'
import { applyContentChanges } from '../../src/main/lsp/text'

const range = (a: number, b: number, c: number, d: number) => ({ start: { line: a, character: b }, end: { line: c, character: d } })

describe('applying content changes', () => {
  it('replaces a range, inserts and deletes', () => {
    expect(applyContentChanges('abc\ndef\n', [{ range: range(0, 1, 0, 2), text: 'X' }])).toBe('aXc\ndef\n')
    expect(applyContentChanges('abc', [{ range: range(0, 3, 0, 3), text: 'd' }])).toBe('abcd')
    expect(applyContentChanges('abc\ndef', [{ range: range(0, 2, 1, 1), text: '' }])).toBe('abef')
  })

  it('applies a batch in order, each change against the text the one before left', () => {
    expect(applyContentChanges('one two', [{ range: range(0, 4, 0, 7), text: 'three' }, { range: range(0, 0, 0, 3), text: '1' }])).toBe('1 three')
  })

  it('counts CRLF and lone CR as one line break and clamps past the end', () => {
    expect(applyContentChanges('a\r\nb\rc', [{ range: range(2, 0, 2, 1), text: 'Z' }])).toBe('a\r\nb\rZ')
    expect(applyContentChanges('ab', [{ range: range(5, 0, 5, 9), text: '!' }])).toBe('ab!')
    expect(applyContentChanges('ab', [{ range: range(0, 99, 0, 99), text: '!' }])).toBe('ab!')
  })

  it('treats a change without a range as the whole new text', () => {
    expect(applyContentChanges('old', [{ text: 'new' }])).toBe('new')
  })

  it('counts UTF-16 units, so an emoji is two characters', () => {
    expect(applyContentChanges('a😀b', [{ range: range(0, 3, 0, 4), text: 'X' }])).toBe('a😀X')
  })
})

describe('capping a reply', () => {
  it('keeps 200 completion items and marks the list incomplete', () => {
    const items = Array.from({ length: 450 }, (_value, index) => ({ label: `i${index}` }))
    const capped = capReply('textDocument/completion', { isIncomplete: false, items })
    expect(capped.truncated).toBe(true)
    expect((capped.result as { items: unknown[]; isIncomplete: boolean }).items).toHaveLength(200)
    expect((capped.result as { isIncomplete: boolean }).isIncomplete).toBe(true)
    expect(capReply('textDocument/completion', items).result).toMatchObject({ isIncomplete: true })
  })

  it('leaves a small reply alone', () => {
    expect(capReply('textDocument/hover', { contents: 'x' })).toEqual({ result: { contents: 'x' }, truncated: false })
  })

  it('shrinks an array under the message limit and drops an object that cannot shrink', () => {
    const big = Array.from({ length: 2000 }, (_value, index) => ({ name: `symbol-${index}`, pad: 'x'.repeat(200) }))
    const capped = capReply('workspace/symbol', big, 64 * 1024)
    expect(capped.truncated).toBe(true)
    expect(JSON.stringify(capped.result).length).toBeLessThanOrEqual(64 * 1024)
    expect((capped.result as unknown[]).length).toBeGreaterThan(0)
    expect(capReply('textDocument/hover', { contents: 'y'.repeat(100_000) }, 1000)).toEqual({ result: null, truncated: true })
  })
})
