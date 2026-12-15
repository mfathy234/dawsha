import { describe, expect, it } from 'vitest'
import {
  completionItems, completionKind, diagnosticToMarker, formattingOptions, fromLspPosition, fromLspRange, mapCompletionItem, mapLocations, mapSignatureHelp, mapSymbols,
  markerToDiagnostic, markupText, toContentChanges, toLspPosition, toLspRange, workspaceEditFiles
} from '../../src/renderer/files/lsp/lspMap'

const range = { startLineNumber: 2, startColumn: 5, endLineNumber: 3, endColumn: 1 }

describe('positions and ranges', () => {
  it('moves between 1-based and 0-based', () => {
    expect(toLspPosition({ lineNumber: 1, column: 1 })).toEqual({ line: 0, character: 0 })
    expect(fromLspPosition({ line: 4, character: 9 })).toEqual({ lineNumber: 5, column: 10 })
    expect(toLspRange(range)).toEqual({ start: { line: 1, character: 4 }, end: { line: 2, character: 0 } })
    expect(fromLspRange(toLspRange(range))).toEqual(range)
  })

  it('converts content changes keeping their order and text', () => {
    const changes = toContentChanges([{ range, rangeLength: 7, text: 'x\ny' }, { range: { ...range, startLineNumber: 1, endLineNumber: 1 }, rangeLength: 0, text: '' }])
    expect(changes).toHaveLength(2)
    expect(changes[0]).toEqual({ range: { start: { line: 1, character: 4 }, end: { line: 2, character: 0 } }, rangeLength: 7, text: 'x\ny' })
    expect(changes[1]?.range?.start.line).toBe(0)
  })
})

describe('diagnostics', () => {
  it('maps severities, codes and tags to markers and back', () => {
    const marker = diagnosticToMarker({ range: { start: { line: 0, character: 1 }, end: { line: 0, character: 4 } }, severity: 2, code: 2304, source: 'ts', message: 'Cannot find name', tags: [1] })
    expect(marker).toMatchObject({ startLineNumber: 1, startColumn: 2, endColumn: 5, severity: 4, code: '2304', source: 'ts', tags: [1] })
    expect(diagnosticToMarker({ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, message: 'm' }).severity).toBe(8)
    expect(diagnosticToMarker({ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, severity: 4, message: 'm' }).severity).toBe(1)
    expect(markerToDiagnostic(marker).severity).toBe(2)
  })
})

describe('completion', () => {
  const fallback = { startLineNumber: 1, startColumn: 3, endLineNumber: 1, endColumn: 5 }

  it('uses the text edit range and text when the server gives one', () => {
    const item = mapCompletionItem({ label: 'log', kind: 2, textEdit: { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 2 } }, newText: 'log()' }, insertTextFormat: 2, detail: 'fn', documentation: { kind: 'markdown', value: 'doc' } }, fallback)
    expect(item).toMatchObject({ label: 'log', kind: 0, insertText: 'log()', insertTextRules: 4, detail: 'fn', documentation: { value: 'doc' }, range: { startLineNumber: 1, startColumn: 1, endColumn: 3 } })
  })

  it('falls back to the word range and the label', () => {
    expect(mapCompletionItem({ label: 'abc', kind: 7 }, fallback)).toMatchObject({ insertText: 'abc', range: fallback, kind: 5 })
    expect(completionKind(undefined)).toBe(18)
    expect(completionKind(99)).toBe(18)
  })

  it('keeps insert and replace ranges apart', () => {
    const r = { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }
    const mapped = mapCompletionItem({ label: 'a', textEdit: { newText: 'a', insert: r, replace: { ...r, end: { line: 0, character: 3 } } } }, fallback)
    expect((mapped.range as { replace: { endColumn: number } }).replace.endColumn).toBe(4)
  })

  it('reads both reply shapes', () => {
    expect(completionItems([{ label: 'a' }])).toHaveLength(1)
    expect(completionItems({ isIncomplete: true, items: [{ label: 'a' }, { label: 'b' }] })).toHaveLength(2)
    expect(completionItems(null)).toEqual([])
  })
})

describe('hover, locations, symbols, signatures', () => {
  it('flattens every markup shape', () => {
    expect(markupText({ kind: 'markdown', value: 'a' })).toBe('a')
    expect(markupText(['x', { language: 'ts', value: 'let a' }])).toBe('x\n\n```ts\nlet a\n```')
    expect(markupText(null)).toBe('')
  })

  it('maps locations and links', () => {
    const r = { start: { line: 1, character: 1 }, end: { line: 1, character: 5 } }
    const list = mapLocations([{ uri: 'file:///a.ts', range: r }, { targetUri: 'file:///b.ts', targetRange: r, targetSelectionRange: r, originSelectionRange: r }, {}])
    expect(list).toHaveLength(2)
    expect(list[1]).toMatchObject({ uri: 'file:///b.ts', originSelectionRange: { startLineNumber: 2 } })
    expect(mapLocations({ uri: 'file:///a.ts', range: r })).toHaveLength(1)
    expect(mapLocations(null)).toEqual([])
  })

  it('maps document symbols and symbol information', () => {
    const r = { start: { line: 0, character: 0 }, end: { line: 4, character: 1 } }
    const mapped = mapSymbols([{ name: 'C', kind: 5, range: r, selectionRange: r, children: [{ name: 'm', kind: 6, range: r }] }, { name: 'f', kind: 12, location: { uri: 'file:///a', range: r }, containerName: 'ns' }])
    expect(mapped[0]).toMatchObject({ name: 'C', kind: 4, children: [{ name: 'm', kind: 5 }] })
    expect(mapped[1]).toMatchObject({ detail: 'ns', kind: 11 })
    expect(mapSymbols(undefined)).toEqual([])
  })

  it('maps signature help', () => {
    expect(mapSignatureHelp(null)).toBeNull()
    const help = mapSignatureHelp({ signatures: [{ label: 'f(a)', documentation: 'd', parameters: [{ label: 'a' }] }], activeParameter: 1 })
    expect(help).toMatchObject({ activeSignature: 0, activeParameter: 1, signatures: [{ label: 'f(a)', documentation: { value: 'd' }, parameters: [{ label: 'a' }] }] })
  })
})

describe('workspace edits', () => {
  it('groups changes and document changes by file and skips file operations', () => {
    const e = { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, newText: 'n' }
    const files = workspaceEditFiles({ changes: { 'file:///a': [e] }, documentChanges: [{ textDocument: { uri: 'file:///a' }, edits: [e] }, { textDocument: { uri: 'file:///b' }, edits: [e] }, { kind: 'rename' }] })
    expect(files).toEqual([{ uri: 'file:///a', edits: [e, e] }, { uri: 'file:///b', edits: [e] }])
    expect(workspaceEditFiles(null)).toEqual([])
  })
})

describe('formatting options', () => {
  it('lets .editorconfig win over the editor settings', () => {
    expect(formattingOptions({ indentStyle: 'tab', tabWidth: 8, trimTrailingWhitespace: true }, { tabSize: 2, insertSpaces: true })).toEqual({ tabSize: 8, insertSpaces: false, trimTrailingWhitespace: true })
    expect(formattingOptions({ indentStyle: 'space', indentSize: 4 }, { tabSize: 2, insertSpaces: false })).toEqual({ tabSize: 4, insertSpaces: true })
    expect(formattingOptions(null, { tabSize: 3, insertSpaces: true })).toEqual({ tabSize: 3, insertSpaces: true })
  })
})
