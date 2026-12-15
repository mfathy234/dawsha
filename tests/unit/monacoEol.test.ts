import { describe, expect, it } from 'vitest'
import { LineEndings, type TextChange } from '../../src/renderer/files/monaco/eol'

function edit(disk: string, changes: TextChange[]): string {
  const endings = new LineEndings(disk)
  let buffer = LineEndings.normalise(disk)
  const ordered = [...changes].sort((a, b) => b.offset - a.offset)
  for (const change of ordered) buffer = buffer.slice(0, change.offset) + change.text + buffer.slice(change.offset + change.length)
  endings.apply(ordered)
  return endings.toDisk(buffer)
}

describe('Monaco line endings', () => {
  it.each(['a\r\nb\r\n', 'a\nb\n', 'a\rb\r', 'one line', ''])('writes an untouched %j back byte for byte', (text) => {
    expect(new LineEndings(text).toDisk(LineEndings.normalise(text))).toBe(text)
  })

  it.each(['a\r\nb\nc\r\n', 'a\nb\r\nc\r', 'a\rb\rc\r'])('keeps every break of a mixed file: %j', (text) => {
    const endings = new LineEndings(text)
    expect(endings.mixed).toBe(text !== 'a\rb\rc\r')
    expect(endings.toDisk(LineEndings.normalise(text))).toBe(text)
  })

  it('uses the file style for a break typed into a CRLF file', () => {
    expect(edit('a\r\nb', [{ offset: 1, length: 0, text: '\n' }])).toBe('a\r\n\r\nb')
  })

  it('keeps the surviving break when a line is deleted from a mixed file', () => {
    expect(edit('a\r\nb\nc', [{ offset: 0, length: 2, text: '' }])).toBe('b\nc')
    expect(edit('a\r\nb\nc', [{ offset: 2, length: 2, text: '' }])).toBe('a\r\nc')
  })

  it('shifts later breaks when text is inserted before them', () => {
    expect(edit('a\r\nb\nc', [{ offset: 0, length: 0, text: 'xyz' }])).toBe('xyza\r\nb\nc')
  })

  it('handles several changes of one edit, last position first', () => {
    expect(edit('a\r\nb\nc\r\nd', [{ offset: 0, length: 1, text: 'AA' }, { offset: 6, length: 1, text: 'D' }])).toBe('AA\r\nb\nc\r\nD')
  })
})
