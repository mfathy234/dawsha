import { mkdtemp, mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { listMcpServers, mcpPaths, type McpPaths } from '../../src/main/mcpServers'
import { addMcpServer, editMcpServer, removeMcpServer } from '../../src/main/mcpWrite'
import type { McpDraft } from '../../src/shared/mcpDraft'

let home = ''
let app = ''
let paths: McpPaths
const projects = () => [{ id: 'p1', name: 'App', folder: app }]
const draft = (over: Partial<McpDraft> = {}): McpDraft => ({ name: 'docs', agents: ['claude'], scope: 'user', projectId: null, transport: 'stdio', command: 'npx', args: ['-y', 'pkg'], env: [], url: '', headers: [], ...over })
const read = (path: string) => readFile(path, 'utf8')
const CODEX = '# my codex\nmodel = "gpt"\n\n[mcp_servers.keep]\ncommand = "keep"\n# note\nstartup_timeout_sec = 20\n\n[mcp_servers.old]\ncommand = "old"\nargs = ["a"]\nenabled = false\n\n[mcp_servers.old.env]\nTOKEN = "tok-secret-value-1234567890"\n\n[profiles.x]\nmodel = "y"\n'

beforeEach(async () => {
  home = await mkdtemp(join(tmpdir(), 'dawsha-mcpw-'))
  app = join(home, 'app')
  await mkdir(app)
  await mkdir(join(home, '.codex'))
  paths = mcpPaths({ DAWSHA_CODEX_HOME: join(home, '.codex'), DAWSHA_GEMINI_HOME: join(home, '.gemini') } as NodeJS.ProcessEnv, home)
  await writeFile(paths.claudeJson, JSON.stringify({ numStartups: 3, mcpServers: { mem: { type: 'stdio', command: 'mem', args: [], env: { K: 'v' }, extra: 1 } }, projects: { [app.replace(/\\/g, '/')]: { allowedTools: ['x'], mcpServers: { api: { command: 'api' } } } } }, null, 2) + '\n')
  await writeFile(paths.codexToml, CODEX)
})
afterEach(() => rm(home, { recursive: true, force: true }))

describe('add', () => {
  it('writes Claude user scope and keeps the rest of the file', async () => {
    expect(await addMcpServer(paths, projects(), draft({ env: [{ key: 'API_KEY', value: 'k' }] }))).toEqual({ ok: true })
    const file = JSON.parse(await read(paths.claudeJson))
    expect(file.numStartups).toBe(3)
    expect(file.mcpServers.mem.extra).toBe(1)
    expect(file.mcpServers.docs).toEqual({ type: 'stdio', command: 'npx', args: ['-y', 'pkg'], env: { API_KEY: 'k' } })
  })
  it('writes Claude local project scope under the existing project key', async () => {
    await addMcpServer(paths, projects(), draft({ name: 'local1', scope: 'project', projectId: 'p1', transport: 'http', url: 'https://a.test/mcp', headers: [{ key: 'Authorization', value: 'Bearer x' }] }))
    const file = JSON.parse(await read(paths.claudeJson))
    const project = file.projects[app.replace(/\\/g, '/')]
    expect(project.allowedTools).toEqual(['x'])
    expect(project.mcpServers.local1).toEqual({ type: 'http', url: 'https://a.test/mcp', headers: { Authorization: 'Bearer x' } })
    expect(Object.keys(project.mcpServers)).toEqual(['api', 'local1'])
  })
  it('creates the project .mcp.json when it is missing', async () => {
    expect(await addMcpServer(paths, projects(), draft({ scope: 'shared', projectId: 'p1' }))).toEqual({ ok: true })
    expect(JSON.parse(await read(join(app, '.mcp.json'))).mcpServers.docs.command).toBe('npx')
  })
  it('writes a Codex table with sub-tables and keeps comments and other tables', async () => {
    await addMcpServer(paths, projects(), draft({ agents: ['codex'], name: 'ctx', env: [{ key: 'A_B', value: 'v "q"' }] }))
    const text = await read(paths.codexToml)
    expect(text.startsWith(CODEX)).toBe(true)
    expect(text).toContain('[mcp_servers.ctx]\ncommand = "npx"\nargs = ["-y", "pkg"]\n\n[mcp_servers.ctx.env]\nA_B = "v \\"q\\""\n')
    const listed = (await listMcpServers(paths, projects())).find((s) => s.id === 'codex:user:ctx')
    expect(listed?.entries[0].value).toBe('v "q"')
  })
  it('writes Gemini http as httpUrl and creates the file', async () => {
    await addMcpServer(paths, projects(), draft({ agents: ['gemini'], transport: 'http', url: 'https://g.test/mcp' }))
    expect(JSON.parse(await read(paths.geminiJson)).mcpServers.docs).toEqual({ httpUrl: 'https://g.test/mcp' })
  })
  it('writes one entry to every ticked agent', async () => {
    await addMcpServer(paths, projects(), draft({ agents: ['claude', 'codex', 'gemini'], name: 'multi' }))
    const names = (await listMcpServers(paths, projects())).filter((s) => s.name === 'multi').map((s) => s.agent)
    expect(names.sort()).toEqual(['claude', 'codex', 'gemini'])
  })
  it('refuses a name that is taken in that agent and scope, and writes nothing', async () => {
    const before = await read(paths.claudeJson)
    const result = await addMcpServer(paths, projects(), draft({ name: 'mem', agents: ['claude', 'gemini'] }))
    expect(result).toMatchObject({ ok: false, errors: { name: 'Claude Code already has a server called mem (User). Pick another name, or edit that one.' } })
    expect(await read(paths.claudeJson)).toBe(before)
    await expect(read(paths.geminiJson)).rejects.toThrow()
  })
  it('allows the same name in another scope', async () => {
    expect(await addMcpServer(paths, projects(), draft({ name: 'mem', scope: 'project', projectId: 'p1' }))).toEqual({ ok: true })
  })
  it('refuses an invalid draft and a file with comments it cannot keep', async () => {
    expect(await addMcpServer(paths, projects(), draft({ command: '' }))).toMatchObject({ ok: false, errors: { command: expect.any(String) } })
    await mkdir(join(home, '.gemini'))
    await writeFile(paths.geminiJson, '{ // note\n "mcpServers": {} }')
    expect(await addMcpServer(paths, projects(), draft({ agents: ['gemini'] }))).toMatchObject({ ok: false })
    expect(await read(paths.geminiJson)).toBe('{ // note\n "mcpServers": {} }')
  })
  it('leaves a backup of the file it replaced', async () => {
    const before = await read(paths.claudeJson)
    await addMcpServer(paths, projects(), draft())
    expect(await read(`${paths.claudeJson}.dawsha-bak`)).toBe(before)
  })
})

describe('edit', () => {
  it('rewrites a Claude entry, keeps its other keys and its place in the list', async () => {
    const result = await editMcpServer(paths, projects(), 'claude:user:mem', draft({ name: 'mem', command: 'mem2', args: [], env: [{ key: 'K', value: '', keep: true }] }))
    expect(result).toEqual({ ok: true })
    const file = JSON.parse(await read(paths.claudeJson))
    expect(file.mcpServers.mem).toMatchObject({ command: 'mem2', env: { K: 'v' }, extra: 1 })
  })
  it('renames a Claude local entry and a Codex table with its sub-table and extra keys', async () => {
    await editMcpServer(paths, projects(), 'claude:local:' + app.replace(/\\/g, '/').toLowerCase() + ':api', draft({ name: 'api2', command: 'api' }))
    expect(Object.keys(JSON.parse(await read(paths.claudeJson)).projects[app.replace(/\\/g, '/')].mcpServers)).toEqual(['api2'])
    await editMcpServer(paths, projects(), 'codex:user:old', draft({ name: 'fresh', command: 'new', args: ['b', 'c'], env: [{ key: 'TOKEN', value: '', keep: true }, { key: 'X', value: '1' }] }))
    const text = await read(paths.codexToml)
    expect(text).toBe(CODEX.replace('[mcp_servers.old]\ncommand = "old"\nargs = ["a"]\nenabled = false', '[mcp_servers.fresh]\ncommand = "new"\nargs = ["b", "c"]\nenabled = false').replace('[mcp_servers.old.env]\nTOKEN = "tok-secret-value-1234567890"\n', '[mcp_servers.fresh.env]\nTOKEN = "tok-secret-value-1234567890"\nX = "1"\n'))
  })
  it('keeps unrelated keys of a Codex server and refuses a taken name', async () => {
    expect(await editMcpServer(paths, projects(), 'codex:user:keep', draft({ name: 'old', command: 'keep' }))).toMatchObject({ ok: false, errors: { name: expect.any(String) } })
    await editMcpServer(paths, projects(), 'codex:user:keep', draft({ name: 'keep', command: 'k2', args: [] }))
    expect(await read(paths.codexToml)).toContain('[mcp_servers.keep]\ncommand = "k2"\nargs = []\n# note\nstartup_timeout_sec = 20\n')
  })
  it('switches a Codex server from command to url', async () => {
    await editMcpServer(paths, projects(), 'codex:user:old', draft({ name: 'old', transport: 'http', url: 'https://h.test', headers: [{ key: 'Authorization', value: 'Bearer z' }] }))
    const text = await read(paths.codexToml)
    expect(text).toContain('[mcp_servers.old]\nurl = "https://h.test"\nenabled = false\n')
    expect(text).toContain('[mcp_servers.old.http_headers]\nAuthorization = "Bearer z"\n')
    expect(text).not.toContain('tok-secret')
  })
  it('refuses an unknown id and a draft with errors', async () => {
    expect(await editMcpServer(paths, projects(), 'claude:user:nope', draft())).toMatchObject({ ok: false })
    expect(await editMcpServer(paths, projects(), 'claude:user:mem', draft({ command: '' }))).toMatchObject({ ok: false })
  })
})

describe('remove', () => {
  it('removes only the Claude entry and its disabled flag', async () => {
    expect(await removeMcpServer(paths, projects(), 'claude:user:mem')).toEqual({ ok: true })
    const file = JSON.parse(await read(paths.claudeJson))
    expect(file.mcpServers).toEqual({})
    expect(file.numStartups).toBe(3)
  })
  it('removes a Codex table and its sub-table, keeping the rest of the file', async () => {
    await removeMcpServer(paths, projects(), 'codex:user:old')
    expect(await read(paths.codexToml)).toBe(CODEX.replace(/\[mcp_servers\.old\][\s\S]*?(?=\[profiles\.x\])/, ''))
  })
  it('removes from a project .mcp.json', async () => {
    await writeFile(join(app, '.mcp.json'), JSON.stringify({ mcpServers: { a: { command: 'a' }, b: { command: 'b' } } }))
    const id = (await listMcpServers(paths, projects())).find((s) => s.name === 'a')!.id
    await removeMcpServer(paths, projects(), id)
    expect(Object.keys(JSON.parse(await read(join(app, '.mcp.json'))).mcpServers)).toEqual(['b'])
  })
  it('reports a missing server', async () => {
    expect(await removeMcpServer(paths, projects(), 'codex:user:gone')).toMatchObject({ ok: false })
  })
})
