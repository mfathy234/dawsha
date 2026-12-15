import { describe, expect, it } from 'vitest'
import { applyTextEdits } from '../../src/renderer/files/monaco/textEdits'
import { outlineFromSymbols } from '../../src/renderer/files/monaco/serverOutline'
import { buildRunProblems, reportBuildProblems } from '../../src/renderer/files/debug/problemsBridge'

const at = (line: number, character: number) => ({ line, character })

describe('applyTextEdits', () => {
  it('applies several edits from the end so earlier offsets stay valid', () => {
    const text = 'let a = 1\nlet b = 2\n'
    const result = applyTextEdits(text, [
      { range: { start: at(0, 4), end: at(0, 5) }, newText: 'first' },
      { range: { start: at(1, 4), end: at(1, 5) }, newText: 'second' }
    ])
    expect(result).toBe('let first = 1\nlet second = 2\n')
  })

  it('handles CRLF text and an edit past the last line', () => {
    expect(applyTextEdits('a\r\nb', [{ range: { start: at(1, 1), end: at(1, 1) }, newText: '!' }])).toBe('a\r\nb!')
    expect(applyTextEdits('a', [{ range: { start: at(5, 0), end: at(5, 0) }, newText: 'x' }])).toBe('ax')
  })
})

describe('outlineFromSymbols', () => {
  const offsetAt = (line: number, column: number): number => (line - 1) * 100 + column - 1

  it('nests document symbols and keeps only types, functions and constants', () => {
    const raw = [{
      name: 'Orders', kind: 5, range: { start: at(0, 0) }, selectionRange: { start: at(0, 6) },
      children: [
        { name: 'Total', kind: 6, range: { start: at(2, 0) }, selectionRange: { start: at(2, 8) } },
        { name: '_count', kind: 8, range: { start: at(1, 0) }, selectionRange: { start: at(1, 4) } }
      ]
    }]
    expect(outlineFromSymbols(raw, offsetAt)).toEqual([
      { name: 'Orders', kind: 'class', from: 6, line: 1, depth: 0 },
      { name: 'Total', kind: 'function', from: 208, line: 3, depth: 1 }
    ])
  })

  it('reads flat symbol information and ignores anything that is not a list', () => {
    expect(outlineFromSymbols([{ name: 'run', kind: 12, location: { range: { start: at(4, 2) } } }], offsetAt)).toHaveLength(1)
    expect(outlineFromSymbols(null, offsetAt)).toEqual([])
  })
})

describe('build problems in the Problems panel', () => {
  it('places a problem inside the checkout and leaves one outside unlinked', () => {
    reportBuildProblems('cfg', [
      { file: 'C:/work/shop/src/Orders.cs', line: 4, column: 2, severity: 'error', code: 'CS1061', message: 'missing' },
      { file: 'C:/elsewhere/Other.cs', line: 1, column: 1, severity: 'warning', code: '', message: 'outside' }
    ])
    const rows = buildRunProblems('C:/work/shop')
    expect(rows.map((row) => row.path)).toEqual(['src/Orders.cs', null])
    expect(rows[0]).toMatchObject({ severity: 'error', code: 'CS1061', source: 'dotnet' })
    reportBuildProblems('cfg', [])
    expect(buildRunProblems('C:/work/shop')).toEqual([])
  })
})
