import { mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import { navigationHits } from '../../src/main/codeNav/locations'
import { fakeLauncher, type FakeOptions } from './support/fakeLanguageServer'
import { languageStack, specFor } from './support/languageStack'

const roots: string[] = []
const stacks: ReturnType<typeof languageStack>[] = []
afterEach(async () => {
  await Promise.all(stacks.splice(0).map((stack) => stack.dispose()))
  roots.splice(0).forEach((root) => rmSync(root, { recursive: true, force: true, maxRetries: 60, retryDelay: 100 }))
})
function fixture(): string {
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-nav-')))
  roots.push(root)
  writeFileSync(join(root, 'tsconfig.json'), JSON.stringify({ compilerOptions: { strict: true }, files: ['a.ts'] }))
  writeFileSync(join(root, 'a.ts'), 'interface Shape { paint(): void }\nclass Circle implements Shape { paint() {} }\nlet shape: Shape = new Circle();\nshape.paint();\n')
  return root
}
const lower = <T extends { file: string }>(items: T[]): T[] => items.map((item) => ({ ...item, file: item.file.toLowerCase() }))
const at = (file: string, line: number, column: number) => ({ file: file.toLowerCase(), line, column })
const textA = 'interface Shape { paint(): void }\nclass Circle implements Shape { paint() {} }\nlet shape: Shape = new Circle();\nshape.paint();\n'

describe('TypeScript through the language host', () => {
  it('resolves an interface definition, its implementation and its references with the real server', async () => {
    const root = fixture()
    const stack = languageStack()
    stacks.push(stack)
    const client = stack.nav(root, 'typescript')
    const file = join(root, 'a.ts')
    expect(lower(await client.query(file, textA, { kind: 'definition', line: 3, column: 13 }))).toContainEqual(at(file, 1, 11))
    await client.warmUp?.(file, textA)
    expect(lower(await client.query(file, textA, { kind: 'implementation', line: 1, column: 12 }))).toContainEqual(at(file, 2, 7))
    expect(lower(await client.query(file, textA, { kind: 'references', line: 1, column: 12 }))).toEqual(expect.arrayContaining([at(file, 3, 12)]))
  })

  it('answers each of two queries about unsaved text with its own text, even when they run together', async () => {
    const root = fixture()
    const stack = languageStack()
    stacks.push(stack)
    const client = stack.nav(root, 'typescript')
    const file = join(root, 'a.ts')
    const unsaved = textA.replace('class Circle', '\nclass Square').replace('new Circle()', 'new Square()')
    await client.query(file, textA, { kind: 'definition', line: 3, column: 13 })
    await client.warmUp?.(file, textA)
    const concurrent = await Promise.all([
      client.query(file, textA, { kind: 'implementation', line: 1, column: 12 }),
      client.query(file, unsaved, { kind: 'implementation', line: 1, column: 12 })
    ])
    expect(concurrent.map(lower)).toEqual([[at(file, 2, 7)], [at(file, 3, 7)]])
  })

  it('reads the new disk contents when navigating from another file after an agent edit', async () => {
    const root = fixture()
    const file = join(root, 'a.ts')
    writeFileSync(file, 'export interface Shape {}\nexport class Circle implements Shape {}\n')
    writeFileSync(join(root, 'b.ts'), 'import { Shape } from "./a";\nlet value: Shape;\n')
    writeFileSync(join(root, 'tsconfig.json'), JSON.stringify({ files: ['a.ts', 'b.ts'] }))
    const stack = languageStack()
    stacks.push(stack)
    const client = stack.nav(root, 'typescript')
    await client.query(file, 'export interface Shape {}\nexport class Circle implements Shape {}\n', { kind: 'implementation', line: 1, column: 19 })
    await client.warmUp?.(file, '')
    writeFileSync(file, 'export interface Shape {}\n\n\n\nexport class Square implements Shape {}\n')
    const results = await client.query(join(root, 'b.ts'), 'import { Shape } from "./a";\nlet value: Shape;\n', { kind: 'implementation', line: 2, column: 13 })
    expect(lower(results)).toContainEqual(at(file, 5, 14))
  })
})

describe('C# through a scripted server', () => {
  const handlers: FakeOptions['handlers'] = {
    'textDocument/definition': (params) => {
      const uri = (params as { textDocument: { uri: string } }).textDocument.uri
      return uri.endsWith('a.cs') ? { uri: 'csharp:/metadata/System.String', range: { start: { line: 0, character: 0 }, end: { line: 0, character: 6 } } } : []
    },
    'textDocument/implementation': (params) => {
      const { textDocument, position } = params as { textDocument: { uri: string }; position: { line: number; character: number } }
      const good = position.line === 0 && position.character === 2
      return good ? [{ targetUri: textDocument.uri, targetRange: { start: { line: 2, character: 4 }, end: { line: 2, character: 8 } }, targetSelectionRange: { start: { line: 2, character: 6 }, end: { line: 2, character: 8 } } }] : []
    }
  }
  function scripted(root: string, options: FakeOptions = {}) {
    const fake = fakeLauncher({ sync: 1, handlers, ...options })
    const stack = languageStack({ launch: fake.launch, detect: async () => ({ ok: true, spec: specFor('csharp:scripted', 'csharp', root) }) })
    stacks.push(stack)
    return { fake, stack, client: stack.nav(root, 'csharp') }
  }

  it('sends UTF-16 positions and the unsaved text, and reads LocationLinks', async () => {
    const root = fixture()
    writeFileSync(join(root, 'a.cs'), 'class A {}')
    const { client } = scripted(root)
    expect(lower(await client.query(join(root, 'a.cs'), 'unsaved ✓', { kind: 'implementation', line: 1, column: 3 }))).toEqual([at(join(root, 'a.cs'), 3, 7)])
  })

  it('marks results the project cannot open as outside without reading them', async () => {
    const root = fixture()
    writeFileSync(join(root, 'a.cs'), 'class A {}')
    const { client } = scripted(root)
    const metadata = await client.query(join(root, 'a.cs'), 'metadata', { kind: 'definition', line: 1, column: 1 })
    expect(await navigationHits(root, metadata, 'csharp')).toMatchObject({ ok: true, outside: true, hits: [] })
  })

  it('reports a request the server never answers as failed instead of hanging', async () => {
    const root = fixture()
    writeFileSync(join(root, 'a.cs'), 'class A {}')
    const never: FakeOptions['handlers'] = { 'textDocument/definition': () => new Promise(() => undefined) }
    const { client, stack } = scripted(root, { handlers: never })
    const pending = stack.service.ask(root, 'a.cs', 'textDocument/definition', { position: { line: 0, character: 0 } }, 'x', 150)
    expect(await pending).toMatchObject({ ok: false, cancelled: true })
    void client
  })

  it('refuses a file outside the project', async () => {
    const root = fixture()
    const { client } = scripted(root)
    await expect(client.query(join(root, '..', 'secret.cs'), 'x', { kind: 'definition', line: 1, column: 1 })).rejects.toThrow()
  })

  it('marks external results without returning or reading their contents', async () => {
    const root = fixture()
    const result = await navigationHits(root, [{ file: join(root, '../secret.ts'), line: 1, column: 1 }, { file: join(root, 'a.ts'), line: 2, column: 7 }], 'typescript')
    expect(result).toMatchObject({ ok: true, outside: true, hits: [{ path: 'a.ts', line: 2, column: 7, preview: 'class Circle implements Shape { paint() {} }' }] })
  })
})
