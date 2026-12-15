import { afterEach, describe, expect, it } from 'vitest'
import { mkdtemp, mkdir, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { configList, detectConfigs, findEntryLine, firstUrl, guessScriptUrl, listConfigs, parseComposeServices, removeConfig, saveConfig, splitCommandLine } from '../../src/main/debug/configs'
import { parseStored, readStored } from '../../src/main/debug/configFile'

const roots: string[] = []
async function fixture(files: Record<string, string>): Promise<string> {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-cfg-')))
  roots.push(root)
  for (const [file, text] of Object.entries(files)) {
    await mkdir(join(root, file, '..'), { recursive: true })
    await writeFile(join(root, file), text)
  }
  return root
}
afterEach(async () => { await Promise.all(roots.splice(0).map((root) => rm(root, { recursive: true, force: true }))) })

const API = {
  'Shop.sln': '',
  'src/Shop.Api/Shop.Api.csproj': '<Project Sdk="Microsoft.NET.Sdk.Web"><PropertyGroup><OutputType>Exe</OutputType></PropertyGroup></Project>',
  'src/Shop.Api/Program.cs': 'using System;\n\nvar app = 1;\nConsole.WriteLine(app);\n',
  'src/Shop.Api/Properties/launchSettings.json': '{"profiles":{"https":{"commandName":"Project","applicationUrl":"https://localhost:7141;http://localhost:5141","environmentVariables":{"ASPNETCORE_ENVIRONMENT":"Development"},"commandLineArgs":"--seed \\"a b\\""}}}'
}

describe('run configuration discovery', () => {
  it('reads .NET profiles with their address, environment and entry line', async () => {
    const root = await fixture(API)
    const { configs } = await detectConfigs(root)
    const net = configs.find((config) => config.kind === 'net')!
    expect(net).toMatchObject({ id: 'src/Shop.Api/Shop.Api.csproj#https', name: 'Shop.Api (https)', group: '.NET: launchSettings.json', url: 'https://localhost:7141', canDebug: true, canHot: true, profile: 'https' })
    expect(net.env).toEqual({ ASPNETCORE_ENVIRONMENT: 'Development' })
    expect(net.entry).toEqual({ path: 'src/Shop.Api/Program.cs', line: 3 })
    expect(net.appArgs).toEqual(['--seed', 'a b'])
    expect(net.args).toContain('--launch-profile https')
  })

  it('groups a project without profiles under its solution', async () => {
    const root = await fixture({ ...API, 'src/Shop.Api/Properties/launchSettings.json': '{}' })
    const net = (await detectConfigs(root)).configs.find((config) => config.kind === 'net')!
    expect(net.group).toBe('.NET: projects in Shop.sln')
    expect(net.id).toBe('src/Shop.Api/Shop.Api.csproj#project')
  })

  it('finds package scripts, compose services and Python entry points', async () => {
    const root = await fixture({
      'package.json': '{"name":"web","main":"server.js","scripts":{"dev":"vite","build":"vite build","start":"node server.js --port 4000"}}',
      'docker-compose.yml': 'services:\n  db:\n    image: postgres\n  cache:\n    image: redis\nvolumes:\n  data: {}\n',
      'main.py': 'print(1)\n'
    })
    const { configs } = await detectConfigs(root)
    expect(configs.filter((config) => config.kind === 'node').map((config) => config.name)).toEqual(['web: dev', 'web: start'])
    expect(configs.find((config) => config.name === 'web: dev')).toMatchObject({ url: 'http://localhost:5173', group: 'Node: package.json scripts', canDebug: true, entry: { path: 'server.js', line: 1 } })
    expect(configs.find((config) => config.name === 'web: start')?.url).toBe('http://localhost:4000')
    expect(configs.filter((config) => config.kind === 'docker').map((config) => config.app)).toEqual(['db', 'cache'])
    expect(configs.find((config) => config.kind === 'docker')).toMatchObject({ group: 'Docker Compose: docker-compose.yml', canDebug: false })
    expect(configs.find((config) => config.kind === 'python')).toMatchObject({ canDebug: true, entry: { path: 'main.py', line: 1 } })
  })

  it('round trips custom configurations through .dawsha/run.json and overrides detected ones', async () => {
    const root = await fixture(API)
    await saveConfig(root, { name: 'Seed demo data', command: 'dotnet run --project tools/Seed', args: '--count 50', cwd: '.', env: { A: '1' } })
    const text = await readFile(join(root, '.dawsha', 'run.json'), 'utf8')
    expect(JSON.parse(text).configurations[0]).toMatchObject({ name: 'Seed demo data', args: '--count 50' })
    let list = await listConfigs(root)
    const custom = list.configs.find((config) => config.kind === 'custom')!
    expect(custom).toMatchObject({ group: 'Custom', custom: true, env: { A: '1' } })

    const detected = list.configs.find((config) => config.kind === 'net')!
    await saveConfig(root, { id: detected.id, name: 'Shop.Api (https)', command: 'dotnet', args: detected.args, cwd: '.', env: { X: '2' }, url: 'https://localhost:9000' })
    list = await listConfigs(root)
    const overridden = list.configs.find((config) => config.id === detected.id)!
    expect(overridden).toMatchObject({ custom: true, env: { X: '2' }, url: 'https://localhost:9000', kind: 'net', canDebug: true })
    expect(list.configs.filter((config) => config.kind === 'net')).toHaveLength(1)

    await removeConfig(root, custom.id)
    expect((await listConfigs(root)).configs.some((config) => config.id === custom.id)).toBe(false)
    expect((await configList(root, 'missing')).selected).toBe(detected.id)
  })

  it('ignores stored entries with a working folder outside the checkout', () => {
    const items = parseStored(JSON.stringify({ configurations: [{ id: 'a', name: 'x', command: 'y', args: '', cwd: '../out', env: {} }, { id: 'b', name: 'ok', command: 'y', args: '', cwd: 'sub', env: { 'bad key': '1', GOOD: '2' } }] }))
    expect(items).toHaveLength(1)
    expect(items[0].env).toEqual({ GOOD: '2' })
  })

  it('reports an unreadable run.json instead of throwing', async () => {
    const root = await fixture({ '.dawsha/run.json': '{ nope' })
    expect((await readStored(root)).warning).toMatch(/run.json/)
  })
})

describe('config helpers', () => {
  it('finds Main or the first top-level statement', () => {
    expect(findEntryLine('class P {\n  static async Task Main(string[] a) {}\n}')).toBe(2)
    expect(findEntryLine('// c\nusing A;\nvar x = 1;')).toBe(3)
    expect(findEntryLine('using A;\nnamespace X;\npublic class C {}')).toBeNull()
  })
  it('splits addresses, command lines and compose files', () => {
    expect(firstUrl('https://a:1;http://b:2')).toBe('https://a:1')
    expect(splitCommandLine('--a "b c" d')).toEqual(['--a', 'b c', 'd'])
    expect(guessScriptUrl('ng serve')).toBe('http://localhost:4200')
    expect(parseComposeServices('services:\n  web:\n    ports: []\n  db:\nnetworks:\n  n:')).toEqual(['web', 'db'])
  })
})
