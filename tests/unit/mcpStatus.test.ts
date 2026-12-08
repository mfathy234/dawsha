import { beforeEach, describe, expect, it } from 'vitest'
import { parseClaudeMcpList } from '../../src/shared/mcpStatus'
import { claudeStatus, claudeStatusCommand, clearStatusCache, folderTrusted, statusById, type ListRunner } from '../../src/main/mcpStatus'
import type { McpServerFull } from '../../src/shared/mcp'

const OUTPUT = `Checking MCP server health...

context7: npx -y @upstash/context7-mcp - ✓ Connected
Microtec Devtools: npx -y @microtec/devtools-mcp --env dev - ✗ Failed to connect
plan: https://plan.internal.example/mcp (HTTP) - ⚠ Needs authentication
plugin:foo:bar: node x.js - ✓ Connected
`

describe('parseClaudeMcpList', () => {
  it('reads connected, failed and needs-auth lines and skips the heading', () => {
    expect(parseClaudeMcpList(OUTPUT)).toEqual([
      { name: 'context7', health: 'connected', reason: null },
      { name: 'Microtec Devtools', health: 'failed', reason: 'Failed to connect' },
      { name: 'plan', health: 'auth', reason: 'Needs authentication' },
      { name: 'plugin:foo:bar', health: 'connected', reason: null }
    ])
  })
  it('handles CRLF and empty output', () => {
    expect(parseClaudeMcpList('a: b - ✓ Connected\r\n')).toHaveLength(1)
    expect(parseClaudeMcpList('')).toEqual([])
  })
})

const server = (id: string, name: string): McpServerFull => ({ id, name, agent: 'claude' }) as McpServerFull

describe('statusById', () => {
  it('gives a project run the project servers and the user servers', () => {
    const servers = [server('claude:user:a', 'a'), server('claude:local:/p:b', 'b'), server('claude:local:/q:b', 'b')]
    const statuses = [{ name: 'a', health: 'connected' as const, reason: null }, { name: 'b', health: 'failed' as const, reason: 'x' }]
    expect(statusById(servers, [{ folderId: '/p', statuses }])).toEqual({ 'claude:user:a': { health: 'connected', reason: null }, 'claude:local:/p:b': { health: 'failed', reason: 'x' } })
  })
})

describe('claudeStatus', () => {
  beforeEach(clearStatusCache)
  const servers = [server('claude:user:context7', 'context7')]
  it('runs once, caches for a minute and refreshes on force', async () => {
    let calls = 0
    const run: ListRunner = async () => ((calls += 1), { ok: true, output: OUTPUT })
    const first = await claudeStatus(servers, [], { run, now: 1000, home: 'h' })
    expect(first.byId['claude:user:context7'].health).toBe('connected')
    await claudeStatus(servers, [], { run, now: 30_000, home: 'h' })
    expect(calls).toBe(1)
    await claudeStatus(servers, [], { run, now: 61_001, home: 'h' })
    expect(calls).toBe(2)
    await claudeStatus(servers, [], { run, now: 61_002, home: 'h', force: true })
    expect(calls).toBe(3)
  })
  it('reports the failure when Claude Code cannot run, without caching it', async () => {
    let calls = 0
    const run: ListRunner = async () => ((calls += 1), { ok: false, error: 'Claude Code did not answer in time.' })
    const report = await claudeStatus(servers, [], { run, now: 1, home: 'h2' })
    expect(report).toEqual({ byId: {}, checkedAt: null, error: 'Claude Code did not answer in time.' })
    await claudeStatus(servers, [], { run, now: 2, home: 'h2' })
    expect(calls).toBe(2)
  })
})

describe('claudeStatusCommand', () => {
  const none = () => null
  it('runs a native program directly, with no shell', () => {
    expect(claudeStatusCommand('C:\bin\claude.exe', 'win32', none)).toEqual({ file: 'C:\bin\claude.exe', args: ['mcp', 'list'] })
  })
  it('runs the program behind an npm shim instead of the shim', () => {
    const behind = () => ({ file: 'C:\node.exe', args: ['C:\cli.js'] })
    expect(claudeStatusCommand('C:\npm\claude.cmd', 'win32', behind)).toEqual({ file: 'C:\node.exe', args: ['C:\cli.js', 'mcp', 'list'] })
  })
  it('starts a bare .cmd by absolute path through cmd.exe without the current directory in its search', () => {
    const command = claudeStatusCommand('C:\npm\claude.cmd', 'win32', none)
    expect(command?.args).toEqual(['/d', '/s', '/c', '""C:\npm\claude.cmd" mcp list"'])
    expect(command?.verbatim).toBe(true)
    expect(command?.env).toEqual({ NoDefaultCurrentDirectoryInExePath: '1' })
  })
  it('has nothing to run when Claude Code is not installed', () => {
    expect(claudeStatusCommand(null, 'win32', none)).toBeNull()
  })
})

describe('folderTrusted', () => {
  const text = JSON.stringify({ projects: { 'C:/Code/App': { hasTrustDialogAccepted: true }, 'C:/Code/Other': { hasTrustDialogAccepted: false }, 'C:/Code/Bare': {} } })
  it('is true only when Claude recorded that the folder was trusted', () => {
    expect(folderTrusted(text, 'c:\\code\\app\\')).toBe(true)
    expect(folderTrusted(text, 'C:/Code/Other')).toBe(false)
    expect(folderTrusted(text, 'C:/Code/Bare')).toBe(false)
    expect(folderTrusted(text, 'C:/Code/Unknown')).toBe(false)
    expect(folderTrusted(null, 'C:/Code/App')).toBe(false)
    expect(folderTrusted('not json', 'C:/Code/App')).toBe(false)
  })
})

describe('claudeStatus trust', () => {
  beforeEach(clearStatusCache)
  it('skips an untrusted project folder and says so on its servers', async () => {
    const servers = [server('claude:user:context7', 'context7'), server('claude:mcpjson:/code/app:db', 'db')]
    const cwds: string[] = []
    const run: ListRunner = async (cwd) => (cwds.push(cwd), { ok: true, output: OUTPUT })
    const report = await claudeStatus(servers, [{ name: 'App', folder: '/code/app' }], { run, now: 1, home: 'h3', trusted: () => false })
    expect(cwds).toEqual(['h3'])
    expect(report.byId['claude:mcpjson:/code/app:db']).toEqual({ health: 'skipped', reason: 'Folder not trusted' })
    expect(report.byId['claude:user:context7'].health).toBe('connected')
  })
  it('runs a trusted project folder', async () => {
    const servers = [server('claude:mcpjson:/code/app:context7', 'context7')]
    const cwds: string[] = []
    const run: ListRunner = async (cwd) => (cwds.push(cwd), { ok: true, output: OUTPUT })
    await claudeStatus(servers, [{ name: 'App', folder: '/code/app' }], { run, now: 1, home: 'h4', trusted: () => true })
    expect(cwds).toEqual(['h4', '/code/app'])
  })
})
