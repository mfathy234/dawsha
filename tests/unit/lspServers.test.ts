import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { detectServer, type DetectDeps } from '../../src/main/lsp/servers'

const folder = join('work', 'app')
function deps(found: Record<string, string>, overrides: Partial<DetectDeps> = {}): DetectDeps {
  return {
    findExecutable: (name) => found[name] ?? null,
    canInstallCsharp: async () => true,
    bundled: () => ({ cli: '/bundle/cli.mjs', tsserver: '/bundle/tsserver.js' }),
    exists: () => false,
    workspaceTypescript: async () => false,
    solution: async () => null,
    nodeCommand: () => ({ command: '/electron', env: { ELECTRON_RUN_AS_NODE: '1' } }),
    logDirectory: (root) => join('data', 'lsp-logs', root),
    ...overrides
  }
}

describe('server detection', () => {
  it('keeps the Roslyn logs in the data folder, never in the project', async () => {
    const found = await detectServer('csharp', folder, 'a.cs', deps({ 'Microsoft.CodeAnalysis.LanguageServer': '/tools/roslyn' }))
    expect(found).toMatchObject({ spec: { args: expect.arrayContaining([join('data', 'lsp-logs', folder)]) } })
    expect(JSON.stringify(found)).not.toContain('.dawsha')
  })


  it('runs the bundled TypeScript server with the bundled TypeScript', async () => {
    const found = await detectServer('typescript', folder, join(folder, 'a.ts'), deps({}))
    expect(found).toMatchObject({ ok: true, spec: { command: '/electron', args: ['/bundle/cli.mjs', '--stdio'], env: { ELECTRON_RUN_AS_NODE: '1' }, initializationOptions: { tsserver: { path: '/bundle/tsserver.js' } } } })
  })

  it('uses the workspace TypeScript only when the person approved that exact path in the app settings', async () => {
    const own = join(folder, 'node_modules', 'typescript', 'lib', 'tsserver.js')
    const optedIn = await detectServer('typescript', folder, 'a.ts', deps({}, { workspaceTypescript: async () => true, exists: (path) => path === own }))
    expect(optedIn).toMatchObject({ spec: { initializationOptions: { tsserver: { path: own } } } })
    const missing = await detectServer('typescript', folder, 'a.ts', deps({}, { workspaceTypescript: async () => true }))
    expect(missing).toMatchObject({ spec: { initializationOptions: { tsserver: { path: '/bundle/tsserver.js' } } } })
    const otherPath = await detectServer('typescript', folder, 'a.ts', deps({}, { workspaceTypescript: async (_folder, tsserver) => tsserver === '/somewhere/else.js', exists: () => true }))
    expect(otherPath).toMatchObject({ spec: { initializationOptions: { tsserver: { path: '/bundle/tsserver.js' } } } })
    const notOptedIn = await detectServer('typescript', folder, 'a.ts', deps({}, { exists: () => true }))
    expect(notOptedIn).toMatchObject({ spec: { initializationOptions: { tsserver: { path: '/bundle/tsserver.js' } } } })
  })

  it('prefers csharp-ls, then Roslyn, then OmniSharp, and names the solution', async () => {
    const solution = join(folder, 'Shop.sln')
    const withSolution = { solution: async () => solution }
    expect(await detectServer('csharp', folder, 'a.cs', deps({ 'csharp-ls': '/tools/csharp-ls', OmniSharp: '/tools/OmniSharp' }, withSolution))).toMatchObject({ ok: true, spec: { label: 'csharp-ls', args: ['--solution', solution], id: `csharp:${solution}`, cwd: folder } })
    expect(await detectServer('csharp', folder, 'a.cs', deps({ 'Microsoft.CodeAnalysis.LanguageServer': '/tools/roslyn', OmniSharp: '/tools/OmniSharp' }, withSolution))).toMatchObject({ spec: { label: 'Roslyn language server', afterInitialize: [{ method: 'solution/open' }] } })
    expect(await detectServer('csharp', folder, 'a.cs', deps({ OmniSharp: '/tools/OmniSharp' }, withSolution))).toMatchObject({ spec: { label: 'OmniSharp', args: ['--languageserver', '-s', solution] } })
  })

  it('reports a missing C# server with the install offer only when a dotnet SDK is present', async () => {
    expect(await detectServer('csharp', folder, 'a.cs', deps({}))).toEqual({ ok: false, language: 'csharp', canInstall: true, message: 'No C# language server found.' })
    expect(await detectServer('csharp', folder, 'a.cs', deps({}, { canInstallCsharp: async () => false }))).toMatchObject({ ok: false, canInstall: false })
  })

  it('finds pyright when it is installed and reports none otherwise', async () => {
    expect(await detectServer('python', folder, 'a.py', deps({ 'pyright-langserver': '/bin/pyright-langserver' }))).toMatchObject({ ok: true, spec: { label: 'pyright', args: ['--stdio'] } })
    expect(await detectServer('python', folder, 'a.py', deps({}))).toMatchObject({ ok: false, language: 'python', canInstall: false })
  })
})
