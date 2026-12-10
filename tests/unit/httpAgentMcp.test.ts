import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { removeLegacyHttpMcp } from '../../src/main/http/mcpRegistration'
import { migrateLegacyHttpMcp } from '../../src/main/http/mcpMigration'
import { HttpMcpAttachments } from '../../src/main/http/mcpAttach'
import { addMcpServer } from '../../src/main/mcpWrite'
import type { McpDraft } from '../../src/shared/mcpDraft'
import { startCliServer, stopCliServer } from '../../src/main/cliServer'
import { HttpAgentBridge } from '../../src/main/http/agentBridge'
import { PaneRegistry } from '../../src/main/paneRegistry'
import { DEFAULT_HTTP_SETTINGS } from '../../src/shared/http/types'
import type { HttpApi } from '../../src/shared/http/api'

describe('HTTP MCP registration and stdio', () => {
  it('removes only the earlier dawsha-http entry that starts --http-mcp from the user-level configs', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'dawsha-http-mcp-'))
    const paths = { claudeJson: join(directory, 'claude.json'), codexToml: join(directory, 'codex.toml'), geminiJson: join(directory, 'gemini.json') }
    const draft = (name: string, agent: 'claude' | 'codex' | 'gemini', args: string[]): McpDraft => ({ name, agents: [agent], scope: 'user', projectId: null, transport: 'stdio', command: 'electron', args, env: [], url: '', headers: [] })
    try {
      for (const agent of ['claude', 'codex', 'gemini'] as const) {
        expect(await addMcpServer(paths, [], draft('dawsha-http', agent, ['C:/x/dawsha-cli.cjs', '--http-mcp']))).toEqual({ ok: true })
        expect(await addMcpServer(paths, [], draft('other', agent, ['serve']))).toEqual({ ok: true })
      }
      expect(await removeLegacyHttpMcp(paths)).toEqual({ removed: 3, failed: [] })
      for (const path of Object.values(paths)) {
        const text = await readFile(path, 'utf8')
        expect(text).not.toContain('dawsha-http')
        expect(text).toContain('other')
      }
      expect(await removeLegacyHttpMcp(paths)).toEqual({ removed: 0, failed: [] })
    } finally { await rm(directory, { recursive: true, force: true }) }
  })
  it('leaves a dawsha-http entry that the person wrote themselves', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'dawsha-http-mcp-'))
    const paths = { claudeJson: join(directory, 'claude.json'), codexToml: join(directory, 'codex.toml'), geminiJson: join(directory, 'gemini.json') }
    try {
      await addMcpServer(paths, [], { name: 'dawsha-http', agents: ['claude'], scope: 'user', projectId: null, transport: 'stdio', command: 'mine', args: ['serve'], env: [], url: '', headers: [] })
      const before = await readFile(paths.claudeJson, 'utf8')
      expect(await removeLegacyHttpMcp(paths)).toEqual({ removed: 0, failed: [] })
      expect(await readFile(paths.claudeJson, 'utf8')).toBe(before)
    } finally { await rm(directory, { recursive: true, force: true }) }
  })
  it('migrates once and records a marker', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'dawsha-http-mcp-'))
    const home = join(directory, 'home')
    const saved = { claude: process.env.DAWSHA_CLAUDE_HOME, codex: process.env.DAWSHA_CODEX_HOME, gemini: process.env.DAWSHA_GEMINI_HOME }
    process.env.DAWSHA_CLAUDE_HOME = join(home, 'c'); process.env.DAWSHA_CODEX_HOME = join(home, 'x'); process.env.DAWSHA_GEMINI_HOME = join(home, 'g')
    const marker = join(directory, 'marker')
    try {
      await migrateLegacyHttpMcp(marker)
      expect(existsSync(marker)).toBe(true)
    } finally {
      for (const [key, value] of [['DAWSHA_CLAUDE_HOME', saved.claude], ['DAWSHA_CODEX_HOME', saved.codex], ['DAWSHA_GEMINI_HOME', saved.gemini]] as const) { if (value === undefined) delete process.env[key]; else process.env[key] = value }
      await rm(directory, { recursive: true, force: true })
    }
  })
  it('attaches the server per pane for each agent and never writes a user config', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'dawsha-http-attach-'))
    let enabled = true
    const attachments = new HttpMcpAttachments({ dir: join(directory, 'http-mcp'), enabled: () => enabled, entrypoint: () => ({ command: 'C:\\app\\dawsha.exe', cliFile: 'C:\\app\\resources\\dawsha-cli.cjs' }), env: {} })
    try {
      const claude = attachments.prepare({ agent: 'claude', id: 'p1' })
      expect(claude.args).toEqual([`--mcp-config=${join(directory, 'http-mcp', 'p1-claude.json')}`])
      const config = JSON.parse(await readFile(join(directory, 'http-mcp', 'p1-claude.json'), 'utf8'))
      expect(config.mcpServers['dawsha-http']).toMatchObject({ command: 'C:\\app\\dawsha.exe', args: ['C:\\app\\resources\\dawsha-cli.cjs', '--http-mcp'], env: { ELECTRON_RUN_AS_NODE: '1' } })
      expect(JSON.stringify(config)).not.toContain('TOKEN=')
      const codex = attachments.prepare({ agent: 'codex', id: 'p2' })
      expect(codex.args.filter(arg => arg === '-c')).toHaveLength(6)
      expect(codex.args).toContain('mcp_servers.dawsha-http.args=["C:\\\\app\\\\resources\\\\dawsha-cli.cjs","--http-mcp"]')
      const gemini = attachments.prepare({ agent: 'gemini', id: 'p3' })
      const settingsPath = gemini.env.GEMINI_CLI_SYSTEM_SETTINGS_PATH
      expect(JSON.parse(await readFile(settingsPath, 'utf8')).mcpServers['dawsha-http'].env.DAWSHA_PANE_TOKEN).toBe('$DAWSHA_PANE_TOKEN')
      expect(attachments.prepare({ agent: 'shell', id: 'p4' })).toEqual({ args: [], env: {} })
      expect(attachments.prepare({ agent: 'claude', id: 'p5', crew: { instructions: '', model: '', effort: '', permissions: 'full', startup: 'none' } as never }).args).toEqual([])
      enabled = false
      expect(attachments.prepare({ agent: 'claude', id: 'p6' })).toEqual({ args: [], env: {} })
      attachments.clear()
      expect(existsSync(settingsPath)).toBe(false)
    } finally { await rm(directory, { recursive: true, force: true }) }
  })
  it('keeps a Gemini system settings file the person already points at', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'dawsha-http-attach-'))
    const mine = join(directory, 'mine.json')
    await writeFile(mine, JSON.stringify({ theme: 'dark', mcpServers: { keep: { command: 'k' } } }))
    const attachments = new HttpMcpAttachments({ dir: join(directory, 'out'), enabled: () => true, entrypoint: () => ({ command: 'e', cliFile: 'c' }), env: { GEMINI_CLI_SYSTEM_SETTINGS_PATH: mine } })
    try {
      const result = attachments.prepare({ agent: 'gemini', id: 'g' })
      const written = JSON.parse(await readFile(result.env.GEMINI_CLI_SYSTEM_SETTINGS_PATH, 'utf8'))
      expect(written.theme).toBe('dark')
      expect(Object.keys(written.mcpServers)).toEqual(['keep', 'dawsha-http'])
      expect(JSON.parse(await readFile(mine, 'utf8')).mcpServers['dawsha-http']).toBeUndefined()
    } finally { await rm(directory, { recursive: true, force: true }) }
  })
  it('offers all seven HTTP tools over MCP stdio without starting the app', async () => {
    const child = spawn(process.execPath, ['build/dawsha-cli.cjs', '--http-mcp'], { cwd: process.cwd(), stdio: ['pipe', 'pipe', 'pipe'] })
    let output = ''
    const answer = new Promise<string>((done, reject) => {
      child.stdout.on('data', chunk => { output += String(chunk); if (output.includes('\n')) done(output.split('\n')[0]) })
      child.once('error', reject)
      child.once('exit', code => { if (!output) reject(new Error(`MCP exited ${code}`)) })
    })
    child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/list' })}\n`)
    try {
      const value = JSON.parse(await answer)
      expect(value.result.tools.map((tool: { name: string }) => tool.name)).toEqual(['http_list', 'http_envs', 'http_run_request', 'http_send', 'http_last_response', 'http_run_collection', 'http_mock'])
    } finally { child.kill() }
  })
  it('routes MCP calls through the live pane authentication on the CLI pipe', async () => {
    const panes = new PaneRegistry()
    const identity = panes.register({ paneId: 'pane', ptyId: 'pty', agent: 'codex', cwd: '/verified-project' })
    const api = { load: async (projectDir: string) => ({ projectDir, collections: [], environments: [{ id: 'env', name: 'Development', variables: [] }], globals: [], activeEnvironmentId: null }) } as unknown as HttpApi
    const bridge = new HttpAgentBridge({ api, panes, settings: () => DEFAULT_HTTP_SETTINGS })
    // A short /tmp path: macOS limits a socket path to 104 bytes and its per-user temp folder is long.
    const pipe = process.platform === 'win32' ? `\\\\.\\pipe\\dawsha-http-mcp-test-${process.pid}-${Date.now()}` : `/tmp/dh-${process.pid}-${Date.now() % 1e6}.sock`
    const server = startCliServer(request => bridge.handle(request), pipe)
    await new Promise<void>((done, reject) => { server.once('listening', done); server.once('error', reject) })
    const child = spawn(process.execPath, ['build/dawsha-cli.cjs', '--http-mcp'], { cwd: process.cwd(), env: { ...process.env, DAWSHA_PIPE: pipe, DAWSHA_PANE_ID: 'pane', DAWSHA_PANE_TOKEN: identity.token }, stdio: ['pipe', 'pipe', 'pipe'] })
    let output = ''
    let errors = ''
    child.stderr.on('data', chunk => { errors += String(chunk) })
    const answer = new Promise<string>((done, reject) => {
      child.stdout.on('data', chunk => { output += String(chunk); if (output.includes('\n')) done(output.split('\n')[0]) })
      child.once('error', reject)
      child.once('exit', code => reject(new Error(`dawsha-cli exited (${code}) before answering: ${errors}`)))
    })
    child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'http_envs', arguments: {} } })}\n`)
    try {
      const response = JSON.parse(await answer)
      expect(JSON.parse(response.result.content[0].text)).toMatchObject({ ok: true, result: [{ id: 'env', name: 'Development' }] })
    } finally { child.kill(); await stopCliServer(server) }
  })
})

describe('HTTP MCP on every agent', () => {
  const entry = { command: 'C:\\app\\dawsha.exe', cliFile: 'C:\\app\\resources\\dawsha-cli.cjs' }
  it('gives Codex and Gemini a tool timeout longer than the two-minute approval wait', async () => {
    const { codexOverrides, geminiSettings, HTTP_TOOL_TIMEOUT_SEC } = await import('../../src/main/http/mcpAttach')
    expect(HTTP_TOOL_TIMEOUT_SEC).toBeGreaterThan(120)
    expect(codexOverrides(entry)).toContain(`mcp_servers.dawsha-http.tool_timeout_sec=${HTTP_TOOL_TIMEOUT_SEC}`)
    expect(codexOverrides(entry)).toContain('mcp_servers.dawsha-http.startup_timeout_sec=30')
    expect(JSON.parse(geminiSettings(entry)).mcpServers['dawsha-http'].timeout).toBe(HTTP_TOOL_TIMEOUT_SEC * 1000)
  })
  it('puts the Codex overrides before the resume subcommand', async () => {
    const { launchSpec } = await import('../../src/main/agentLaunch')
    const directory = await mkdtemp(join(tmpdir(), 'dawsha-codex-'))
    const saved = { command: process.env.DAWSHA_CODEX_COMMAND, path: process.env.PATH }
    const program = join(directory, process.platform === 'win32' ? 'codex.exe' : 'codex')
    await writeFile(program, '')
    process.env.PATH = `${directory}${process.platform === 'win32' ? ';' : ':'}${saved.path ?? ''}`
    delete process.env.DAWSHA_CODEX_COMMAND
    try {
      const spec = launchSpec({ id: 'x', agent: 'codex', cwd: process.cwd(), resume: true, sessionId: 'abc', cols: 80, rows: 24 }, process.platform, undefined, ['-c', 'mcp_servers.x=1'])
      expect(typeof spec).toBe('object')
      if (typeof spec === 'object') expect(spec.args.slice(-4)).toEqual(['-c', 'mcp_servers.x=1', 'resume', 'abc'])
    } finally {
      process.env.PATH = saved.path
      if (saved.command !== undefined) process.env.DAWSHA_CODEX_COMMAND = saved.command
      await rm(directory, { recursive: true, force: true })
    }
  })
  it('tells agents how to use the CLI when the tools are missing', async () => {
    const { DAWSHA_SKILL } = await import('../../src/shared/dawshaSkill')
    expect(DAWSHA_SKILL).toContain('not listed in your session')
    expect(DAWSHA_SKILL).toContain('dawsha http send "curl https://example.test/x"')
    expect(DAWSHA_SKILL).toContain('DAWSHA_PANE_TOKEN')
  })
})
