import { spawn } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { createPackageWithOptions } from '@electron/asar'
import { build } from 'esbuild'
import { expect, it } from 'vitest'

const require = createRequire(import.meta.url)
const harness = `
import { app } from 'electron'
import { writeFileSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createLspHost } from './src/main/lsp/host'
import { launchServer } from './src/main/lsp/launch'
import { bundledTypescript, defaultDeps, detectServer } from './src/main/lsp/servers'
const [project, output] = process.argv.slice(-2)
for (const event of ['uncaughtException', 'unhandledRejection']) process.on(event, error => { writeFileSync(output, JSON.stringify({ error: String(error && error.stack || error) })); app.exit(1) })
app.whenReady().then(async () => {
  const host = createLspHost({ launch: launchServer, emit: () => undefined })
  try {
    const file = join(project, 'a.ts'), text = readFileSync(file, 'utf8')
    const found = await detectServer('typescript', project, file, defaultDeps(async () => false, () => null))
    if (!found.ok) throw new Error(found.message)
    const uri = pathToFileURL(file).href
    await host.handle({ id: 1, op: 'open', spec: found.spec, uri, languageId: 'typescript', version: 1, text })
    const ask = (id, method, position) => host.handle({ id, op: 'request', key: found.spec.id, spec: found.spec, method, params: { textDocument: { uri }, position }, timeoutMs: 15000 })
    const definition = await ask(2, 'textDocument/definition', { line: 2, character: 8 })
    const implementation = await ask(3, 'textDocument/implementation', { line: 0, character: 11 })
    writeFileSync(output, JSON.stringify({ definition, implementation, module: bundledTypescript().tsserver, cli: bundledTypescript().cli }))
    await host.dispose()
    app.quit()
  } catch (error) {
    writeFileSync(output, JSON.stringify({ error: error.message }))
    await host.dispose()
    app.exit(1)
  }
})
`

async function archive(directory: string): Promise<string> {
  const source = join(directory, 'source')
  mkdirSync(join(source, 'node_modules'), { recursive: true })
  writeFileSync(join(source, 'package.json'), JSON.stringify({ name: 'dawsha-navigation-test', version: '1.0.0', main: 'main.cjs' }))
  cpSync(dirname(require.resolve('typescript/package.json')), join(source, 'node_modules/typescript'), { recursive: true })
  cpSync(dirname(require.resolve('typescript-language-server/package.json')), join(source, 'node_modules/typescript-language-server'), { recursive: true })
  await build({ stdin: { contents: harness, resolveDir: process.cwd(), sourcefile: 'packaged-navigation.ts' }, bundle: true, platform: 'node', format: 'cjs', outfile: join(source, 'main.cjs'), external: ['electron', 'typescript/*', 'typescript-language-server/*'], logLevel: 'silent' })
  const config = require('js-yaml').load(readFileSync('electron-builder.yml', 'utf8')) as { asarUnpack: string[] }
  const path = join(directory, 'app.asar')
  const patterns = config.asarUnpack.map(pattern => `**/${pattern}`)
  await createPackageWithOptions(source, path, { unpack: `{${patterns.join(',')}}` })
  return path
}

let lastLog = ''

async function runElectron(app: string, project: string, output: string): Promise<number | null> {
  const { ELECTRON_RUN_AS_NODE: _nodeMode, ...inherited } = process.env
  const env = { ...inherited, ELECTRON_ENABLE_LOGGING: '1' }
  return new Promise((resolve, reject) => {
    const child = spawn(require('electron') as string, [...(process.platform === 'linux' ? ['--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage'] : []), app, project, output], { windowsHide: true, shell: false, env, stdio: ['ignore', 'pipe', 'pipe'] })
    let log = ''
    lastLog = ''
    child.stdout?.on('data', chunk => { log += chunk })
    child.stderr?.on('data', chunk => { log += chunk })
    const timer = setTimeout(() => { child.kill(); reject(new Error(`Packaged utility test timed out.
${log.slice(-3000)}`)) }, 20_000)
    child.once('error', error => { clearTimeout(timer); reject(error) })
    child.once('exit', code => { clearTimeout(timer); lastLog = log; resolve(code) })
  })
}

it('runs the bundled language server for definition and implementation from an ASAR app', async () => {
  const directory = mkdtempSync(join(tmpdir(), 'dawsha-asar-'))
  try {
    const project = join(directory, 'project')
    mkdirSync(project)
    writeFileSync(join(project, 'a.ts'), 'interface Shape {}\nclass Circle implements Shape {}\nlet s: Shape = new Circle();\n')
    const output = join(directory, 'result.json')
    const code = await runElectron(await archive(directory), project, output)
    expect(existsSync(output), `Electron exited with ${code} before writing a result.
${lastLog.slice(-3000)}`).toBe(true)
    const result = JSON.parse(readFileSync(output, 'utf8'))
    const diagnostics = require('node:fs').existsSync(output + '.stderr') ? readFileSync(output + '.stderr', 'utf8') : ''
    expect(result.error, diagnostics).toBeUndefined()
    expect(code).toBe(0)
    expect(result.module).toContain('app.asar.unpacked')
    expect(result.cli).toContain('app.asar.unpacked')
    expect(result.definition).toMatchObject({ ok: true, result: [expect.objectContaining({ targetSelectionRange: expect.objectContaining({ start: { line: 0, character: 10 } }) })] })
    expect(result.implementation).toMatchObject({ ok: true, result: [expect.objectContaining({ range: expect.objectContaining({ start: { line: 1, character: 6 } }) })] })
  } finally {
    rmSync(directory, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 })
  }
})
