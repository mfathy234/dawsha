import { beforeEach, describe, expect, it, vi } from 'vitest'
import { DocumentSync, type SyncModel } from '../../src/renderer/files/lsp/documentSync'
import { LspClient } from '../../src/renderer/files/lsp/lspClient'
import { installLanguageProviders, APPLY_EDIT_COMMAND_ID, EXECUTE_COMMAND_ID } from '../../src/renderer/files/lsp/providers'
import { lspStore, LspStore } from '../../src/renderer/files/lsp/lspStore'
import { registerLspFolder, resetLspFolders } from '../../src/renderer/files/lsp/lspWorkspace'
import type { LspApi } from '../../src/shared/lspIpc'

function fakeApi(reply: (method: string, params: unknown) => unknown = () => null) {
  const calls: Array<{ method: string; params: unknown; path: string; requestId: number }> = []
  const api = {
    open: vi.fn(async () => null), change: vi.fn(), close: vi.fn(), cancel: vi.fn(),
    request: vi.fn(async (request: { method: string; params: unknown; path: string; requestId: number }) => {
      calls.push(request)
      return { ok: true as const, result: reply(request.method, request.params) }
    }),
    state: vi.fn(), restart: vi.fn(), install: vi.fn(), onDiagnostics: vi.fn(() => () => undefined), onState: vi.fn(() => () => undefined)
  }
  return { api: api as unknown as LspApi & typeof api, calls }
}

function fakeModel(fsPath: string, text = 'let a = 1') {
  const content: Array<(event: { changes: never[]; versionId: number }) => void> = []
  const dispose: Array<() => void> = []
  let version = 1
  const model = {
    uri: { fsPath, toString: () => `file://${fsPath}` },
    getValue: () => text, getValueLength: () => text.length, getVersionId: () => version, isDisposed: () => false,
    onDidChangeContent: (listener: (typeof content)[number]) => { content.push(listener); return { dispose: () => content.splice(content.indexOf(listener), 1) } },
    onWillDispose: (listener: () => void) => { dispose.push(listener); return { dispose: () => undefined } },
    getWordUntilPosition: () => ({ word: 'a', startColumn: 5, endColumn: 6 }),
    getWordAtPosition: () => ({ word: 'a', startColumn: 5, endColumn: 6 }),
    getValueInRange: () => 'a'
  }
  return {
    model: model as unknown as SyncModel & typeof model,
    edit: (changes: never[]) => { version += 1; for (const listener of [...content]) listener({ changes, versionId: version }) },
    dispose: () => { for (const listener of dispose) listener() }
  }
}

beforeEach(() => resetLspFolders())

describe('DocumentSync', () => {
  it('sends the full text once, then incremental changes, then close', () => {
    registerLspFolder('/proj')
    const { api } = fakeApi()
    const sync = new DocumentSync(() => api, new LspStore())
    const doc = fakeModel('/proj/src/a.ts')
    expect(sync.track(doc.model)).toBe(true)
    expect(sync.track(doc.model)).toBe(true)
    expect(api.open).toHaveBeenCalledTimes(1)
    expect(api.open).toHaveBeenCalledWith({ folder: '/proj', path: 'src/a.ts', version: 1, text: 'let a = 1' })
    doc.edit([{ range: { startLineNumber: 1, startColumn: 9, endLineNumber: 1, endColumn: 10 }, rangeLength: 1, text: '22' }] as never)
    expect(api.change).toHaveBeenCalledWith({ folder: '/proj', path: 'src/a.ts', version: 2, changes: [{ range: { start: { line: 0, character: 8 }, end: { line: 0, character: 9 } }, rangeLength: 1, text: '22' }] })
    doc.dispose()
    expect(api.close).toHaveBeenCalledWith({ folder: '/proj', path: 'src/a.ts' })
    expect(sync.size).toBe(0)
  })

  it('ignores files outside the folders, without a server or over 2 MB', () => {
    registerLspFolder('/proj')
    const { api } = fakeApi()
    const sync = new DocumentSync(() => api, new LspStore())
    expect(sync.track(fakeModel('/elsewhere/a.ts').model)).toBe(false)
    expect(sync.track(fakeModel('/proj/readme.md').model)).toBe(false)
    expect(sync.track(fakeModel('/proj/big.ts', 'x'.repeat(2 * 1024 * 1024 + 1)).model)).toBe(false)
    expect(api.open).not.toHaveBeenCalled()
  })
})

describe('LspClient', () => {
  it('cancels the host request when the token fires and drops the answer', async () => {
    let fire = (): void => undefined
    const { api } = fakeApi()
    api.request.mockImplementation(async () => { fire(); return { ok: true as const, result: 'late' } })
    const token = { isCancellationRequested: false, onCancellationRequested: (listener: () => void) => { fire = () => { token.isCancellationRequested = true; listener() }; return { dispose: () => undefined } } }
    const result = await new LspClient(() => api).request({ folder: '/p', path: 'a.ts' }, 'textDocument/hover', {}, token)
    expect(result).toBeNull()
    expect(api.cancel).toHaveBeenCalledTimes(1)
    expect(api.cancel).toHaveBeenCalledWith(api.request.mock.calls[0]?.[0].requestId)
  })

  it('returns null for a failed reply', async () => {
    const { api } = fakeApi()
    api.request.mockResolvedValue({ ok: false, error: 'x' } as never)
    expect(await new LspClient(() => api).request({ folder: '/p', path: 'a.ts' }, 'm', {})).toBeNull()
  })
})

describe('installLanguageProviders', () => {
  function fakeMonaco(models: unknown[]) {
    const registered: Record<string, Array<{ languages: string[]; provider: Record<string, (...args: never[]) => unknown> }>> = {}
    const register = (name: string) => (languages: string[], provider: Record<string, (...args: never[]) => unknown>) => { (registered[name] ??= []).push({ languages, provider }); return { dispose: () => undefined } }
    const commands = new Map<string, (...args: never[]) => unknown>()
    const markers: Array<{ model: unknown; owner: string; markers: unknown[] }> = []
    const created: Array<(model: unknown) => void> = []
    const monaco = {
      Uri: { parse: (value: string) => ({ toString: () => value, fsPath: decodeURIComponent(new URL(value).pathname) }) },
      Range: class {},
      editor: {
        getModels: () => models, getModel: () => null, onDidCreateModel: (listener: (model: unknown) => void) => { created.push(listener) },
        setModelMarkers: (model: unknown, owner: string, list: unknown[]) => { markers.push({ model, owner, markers: list }) },
        registerCommand: (id: string, handler: (...args: never[]) => unknown) => { commands.set(id, handler) }
      },
      languages: Object.fromEntries(['CompletionItem', 'Hover', 'SignatureHelp', 'Definition', 'TypeDefinition', 'Implementation', 'Reference', 'DocumentHighlight', 'DocumentSymbol', 'Rename', 'CodeAction', 'DocumentFormattingEdit', 'DocumentRangeFormattingEdit']
        .map((kind) => [`register${kind}Provider`, register(kind)]))
    }
    return { monaco: monaco as never, registered, commands, markers, created }
  }

  it('registers each feature once, syncs open models and mirrors diagnostics as markers', async () => {
    registerLspFolder('/proj')
    const { api } = fakeApi((method) => method === 'textDocument/hover' ? { contents: { kind: 'markdown', value: 'const a: number' }, range: { start: { line: 0, character: 4 }, end: { line: 0, character: 5 } } } : null)
    ;(globalThis as unknown as { window: unknown }).window = { gridApi: { lsp: api, editorConfig: async () => ({ indentStyle: 'tab', tabWidth: 8 }) } }
    const doc = fakeModel('/proj/src/a.ts')
    const { monaco, registered, markers, commands } = fakeMonaco([doc.model])
    installLanguageProviders(monaco)
    installLanguageProviders(monaco)
    expect(Object.keys(registered)).toHaveLength(13)
    expect(registered.Hover).toHaveLength(1)
    expect(commands.has(EXECUTE_COMMAND_ID)).toBe(true)
    expect(api.open).toHaveBeenCalledTimes(1)

    const hover = await registered.Hover?.[0]?.provider.provideHover?.(doc.model as never, { lineNumber: 1, column: 5 } as never, { isCancellationRequested: false, onCancellationRequested: () => ({ dispose: () => undefined }) } as never) as { contents: Array<{ value: string }>; range: { startColumn: number } }
    expect(hover.contents[0]?.value).toBe('const a: number')
    expect(hover.range.startColumn).toBe(5)

    lspStore.setDiagnostics({ folder: '/proj', path: 'src/a.ts', diagnostics: [{ range: { start: { line: 0, character: 4 }, end: { line: 0, character: 5 } }, severity: 1, message: 'bad' }] })
    const last = markers[markers.length - 1]
    expect(last?.owner).toBe('lsp')
    expect(last?.markers).toMatchObject([{ message: 'bad', severity: 8, startLineNumber: 1 }])
  })

  it('maps completion with the server items and word fallback, and sends the trigger', async () => {
    registerLspFolder('/proj')
    const { api, calls } = fakeApi(() => ({ isIncomplete: false, items: [{ label: 'toFixed', kind: 2 }] }))
    ;(globalThis as unknown as { window: unknown }).window = { gridApi: { lsp: api, editorConfig: async () => null } }
    const doc = fakeModel('/proj/src/b.ts')
    const { monaco, registered } = fakeMonaco([])
    installLanguageProviders(monaco)
    const provider = registered.CompletionItem?.[0]?.provider
    const result = await provider?.provideCompletionItems?.(doc.model as never, { lineNumber: 1, column: 6 } as never, { triggerKind: 1, triggerCharacter: '.' } as never, { isCancellationRequested: false, onCancellationRequested: () => ({ dispose: () => undefined }) } as never) as { suggestions: Array<{ label: string; insertText: string }> }
    expect(result.suggestions).toMatchObject([{ label: 'toFixed', insertText: 'toFixed' }])
    expect(calls[0]).toMatchObject({ method: 'textDocument/completion', path: 'src/b.ts', params: { position: { line: 0, character: 5 }, context: { triggerKind: 2, triggerCharacter: '.' } } })
  })

  it('lists code actions without writing any file, and writes once when the action runs', async () => {
    registerLspFolder('/proj')
    const edit = { changes: { 'file:///proj/src/other.ts': [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, newText: 'x' }] } }
    const { api } = fakeApi((method) => method === 'textDocument/codeAction' ? [{ title: 'Fix it', edit }] : null)
    ;(globalThis as unknown as { window: unknown }).window = { gridApi: { lsp: api, editorConfig: async () => null } }
    const doc = fakeModel('/proj/src/a.ts')
    const { monaco, registered, commands } = fakeMonaco([doc.model])
    const applyExternalEdits = vi.fn(async () => true)
    installLanguageProviders(monaco, { applyExternalEdits })
    const token = { isCancellationRequested: false, onCancellationRequested: () => ({ dispose: () => undefined }) }
    const listed = await registered.CodeAction?.[0]?.provider.provideCodeActions?.(doc.model as never, { startLineNumber: 1, startColumn: 1, endLineNumber: 1, endColumn: 1 } as never, { markers: [], trigger: 1 } as never, token as never) as { actions: Array<{ command?: { id: string; arguments: unknown[] } }> }
    expect(applyExternalEdits).not.toHaveBeenCalled()
    const command = listed.actions[0]?.command
    expect(command?.id).toBe(APPLY_EDIT_COMMAND_ID)
    await commands.get(APPLY_EDIT_COMMAND_ID)?.(...([undefined, ...(command?.arguments ?? [])] as never[]))
    expect(applyExternalEdits).toHaveBeenCalledTimes(1)
    expect(applyExternalEdits).toHaveBeenCalledWith([{ uri: 'file:///proj/src/other.ts', edits: edit.changes['file:///proj/src/other.ts'] }], '/proj')
  })
})
