import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, expect, it, vi } from 'vitest'
import { CodeNavExtras } from '../../src/main/codeNav/extras'
import { EditPreviews } from '../../src/main/codeNav/editPreviews'
import { CodeNavRouter } from '../../src/main/codeNav/router'
import { fakeLauncher } from './support/fakeLanguageServer'
import { languageStack, specFor } from './support/languageStack'

let root: string
let stack: ReturnType<typeof languageStack>
afterEach(async () => { await stack?.dispose(); if (root) rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 50 }) })

const range = { start: { line: 0, character: 6 }, end: { line: 0, character: 12 } }
async function fixture(): Promise<CodeNavExtras> {
  root = mkdtempSync(join(tmpdir(), 'dawsha-extras-lsp-'))
  writeFileSync(join(root, 'a.cs'), 'class Widget {}\n  Widget w;\n')
  const fake = fakeLauncher({
    handlers: {
      'textDocument/hover': () => ({ contents: { kind: 'markdown', value: '**Widget** documentation' } }),
      'textDocument/rename': (params) => ({ documentChanges: [{ textDocument: { uri: (params as { textDocument: { uri: string } }).textDocument.uri, version: 1 }, edits: [{ range, newText: (params as { newName: string }).newName }] }] }),
      'textDocument/prepareCallHierarchy': (params) => [{ name: 'Widget', kind: 5, uri: (params as { textDocument: { uri: string } }).textDocument.uri, range, selectionRange: range, data: { keep: true } }],
      'callHierarchy/incomingCalls': (params) => [{ from: { ...(params as { item: object }).item, name: 'Caller' }, fromRanges: [{ start: { line: 1, character: 2 }, end: { line: 1, character: 8 } }] }],
      'callHierarchy/outgoingCalls': (params) => [{ to: { ...(params as { item: object }).item, name: 'Callee' }, fromRanges: [range] }]
    }
  })
  stack = languageStack({ launch: fake.launch, detect: async () => ({ ok: true, spec: specFor('csharp:scripted', 'csharp', root) }) })
  const client = stack.nav(root, 'csharp')
  await stack.service.ensure(root, 'a.cs')
  await vi.waitFor(() => expect(client.state).toBe('ready'))
  return new CodeNavExtras(new CodeNavRouter({ typescript: () => { throw new Error('Unexpected TypeScript') }, csharp: async () => client, canInstall: async () => false }), new EditPreviews())
}
const request = { path: 'a.cs', symbol: 'Widget', line: 1, column: 7 }

it('supports C# hover, workspace rename and both call directions through the language host', async () => {
  const extras = await fixture()
  expect(await extras.hover(root, request)).toMatchObject({ ok: true, engine: 'csharp', documentation: '**Widget** documentation' })
  const preview = await extras.renameSymbol(root, { ...request, action: 'preview', newName: 'Gadget' })
  expect(preview).toMatchObject({ ok: true, engine: 'csharp', files: [{ path: 'a.cs', matches: 1 }] })
  if (!preview.ok || preview.action !== 'preview') throw new Error('No preview')
  expect(await extras.renameSymbol(root, { action: 'apply', previewId: preview.previewId, dirtyPaths: [] })).toMatchObject({ ok: true, files: [{ ok: true }] })
  expect(readFileSync(join(root, 'a.cs'), 'utf8')).toContain('class Gadget')
  expect(await extras.callHierarchy(root, { ...request, direction: 'incoming' })).toMatchObject({ ok: true, engine: 'csharp', items: [{ name: 'Caller', calls: [{ line: 2, column: 3 }] }] })
  expect(await extras.callHierarchy(root, { ...request, direction: 'outgoing' })).toMatchObject({ ok: true, items: [{ name: 'Callee', calls: [{ line: 1, column: 7 }] }] })
})
