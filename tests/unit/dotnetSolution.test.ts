import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, expect, it } from 'vitest'
import { resolveExecutable } from '../../src/main/executables'
import { defaultDeps, detectServer } from '../../src/main/lsp/servers'
import { languageStack } from './support/languageStack'

const csharpLs = process.env.DAWSHA_TEST_CSHARP_LS ?? resolveExecutable(process.platform === 'win32' ? 'csharp-ls.exe' : 'csharp-ls', [join(homedir(), '.dotnet', 'tools')])
const dotnet = resolveExecutable(process.platform === 'win32' ? 'dotnet.exe' : 'dotnet')
const roots: string[] = []
afterAll(() => roots.splice(0).forEach((root) => rmSync(root, { recursive: true, force: true, maxRetries: 60, retryDelay: 100 })))

const run = (cwd: string, args: string[]): void => { execFileSync(dotnet as string, args, { cwd, stdio: 'ignore', windowsHide: true, timeout: 120_000 }) }

function memoryOfServers(): { csharpLsMb: number; dotnetMb: number } {
  const sample = (name: string): number => {
    try {
      if (process.platform === 'win32') {
        const out = execFileSync('powershell', ['-NoProfile', '-Command', `(Get-Process ${name} -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum`], { encoding: 'utf8', windowsHide: true })
        return Math.round(Number(out.trim() || 0) / 1048576)
      }
      const out = execFileSync('ps', ['-C', name, '-o', 'rss='], { encoding: 'utf8' })
      return Math.round(out.split('\n').reduce((sum, line) => sum + Number(line.trim() || 0), 0) / 1024)
    } catch { return 0 }
  }
  return { csharpLsMb: sample('csharp-ls'), dotnetMb: sample('dotnet') }
}

it.skipIf(!csharpLs || !dotnet)('serves a two-project .NET solution: diagnostics, hover and a definition across the project reference', async () => {
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-dotnet-')))
  roots.push(root)
  run(root, ['new', 'sln', '-n', 'Shop', '--format', 'sln'])
  run(root, ['new', 'classlib', '-n', 'Shop.Core', '-f', 'net8.0', '--no-restore'])
  run(root, ['new', 'console', '-n', 'Shop.App', '-f', 'net8.0', '--no-restore'])
  run(root, ['sln', 'add', join('Shop.Core', 'Shop.Core.csproj'), join('Shop.App', 'Shop.App.csproj')])
  run(root, ['add', join('Shop.App', 'Shop.App.csproj'), 'reference', join('Shop.Core', 'Shop.Core.csproj')])
  writeFileSync(join(root, 'Shop.Core', 'Order.cs'), 'namespace Shop.Core;\n\npublic class Order\n{\n    public int Total => 1;\n}\n')
  rmSync(join(root, 'Shop.Core', 'Class1.cs'), { force: true })
  const program = 'using Shop.Core;\n\nvar order = new Order();\nint bad = "text";\nSystem.Console.WriteLine(order.Total);\n'
  mkdirSync(join(root, 'Shop.App'), { recursive: true })
  writeFileSync(join(root, 'Shop.App', 'Program.cs'), program)
  run(root, ['restore', 'Shop.sln'])

  const deps = defaultDeps(async () => false, (name) => name === 'csharp-ls' ? csharpLs as string : null, { approved: () => false }, tmpdir())
  const stack = languageStack({ detect: (language, folder, file) => detectServer(language as 'csharp', folder, file, deps) })
  try {
    const started = Date.now()
    const state = await stack.service.open({ folder: root, path: 'Shop.App/Program.cs', version: 1, text: program })
    expect(state).toMatchObject({ language: 'csharp', server: 'csharp-ls' })
    await waitUntil(() => stack.diagnostics.some((event) => event.path === 'Shop.App/Program.cs' && event.diagnostics.length > 0), 180_000)
    const firstDiagnostics = Date.now() - started
    const diagnostic = stack.diagnostics.find((event) => event.path === 'Shop.App/Program.cs' && event.diagnostics.length > 0)
    expect(JSON.stringify(diagnostic)).toMatch(/CS0029|convert/i)
    const memory = memoryOfServers()

    const definition = await stack.service.request({ folder: root, path: 'Shop.App/Program.cs', method: 'textDocument/definition', params: { position: { line: 2, character: 18 } }, requestId: 1 })
    expect(JSON.stringify(definition)).toContain('Order.cs')
    const hover = await stack.service.request({ folder: root, path: 'Shop.App/Program.cs', method: 'textDocument/hover', params: { position: { line: 4, character: 33 } }, requestId: 2 })
    expect(JSON.stringify(hover)).toContain('Total')
    console.log(`dotnet solution: first diagnostics ${firstDiagnostics} ms, csharp-ls ${memory.csharpLsMb} MB, all dotnet processes on the machine ${memory.dotnetMb} MB, states ${stack.states.map((entry) => entry.state).join('>')}`)
  } finally {
    await stack.dispose()
  }
}, 300_000)

async function waitUntil(check: () => boolean, ms: number): Promise<void> {
  const end = Date.now() + ms
  while (!check()) {
    if (Date.now() > end) throw new Error('timed out waiting for diagnostics')
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
}
