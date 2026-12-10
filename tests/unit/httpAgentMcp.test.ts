import { spawn } from 'node:child_process'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { syncHttpMcp } from '../../src/main/http/mcpRegistration'
import { startCliServer, stopCliServer } from '../../src/main/cliServer'
import { HttpAgentBridge } from '../../src/main/http/agentBridge'
import { PaneRegistry } from '../../src/main/paneRegistry'
import { DEFAULT_HTTP_SETTINGS } from '../../src/shared/http/types'
import type { HttpApi } from '../../src/shared/http/api'

describe('HTTP MCP registration and stdio', () => {
  it('uses existing config writers for all agents and removes only dawsha-http when disabled', async () => {
    const directory = await mkdtemp(join(tmpdir(), 'dawsha-http-mcp-'))
    const paths = { claudeJson: join(directory, 'claude.json'), codexToml: join(directory, 'codex.toml'), geminiJson: join(directory, 'gemini.json') }
    try {
      expect(await syncHttpMcp(true, { command: process.execPath, cliFile: resolve('build/dawsha-cli.cjs') }, paths)).toEqual({ ok: true })
      expect((await readFile(paths.claudeJson, 'utf8'))).toContain('dawsha-http')
      expect((await readFile(paths.codexToml, 'utf8'))).toContain('dawsha-http')
      expect((await readFile(paths.geminiJson, 'utf8'))).toContain('dawsha-http')
      expect(await syncHttpMcp(true, { command: process.execPath, cliFile: resolve('build/dawsha-cli.cjs') }, paths)).toEqual({ ok: true })
      expect(await syncHttpMcp(false, { command: process.execPath, cliFile: resolve('build/dawsha-cli.cjs') }, paths)).toEqual({ ok: true })
      for (const path of Object.values(paths)) expect(await readFile(path, 'utf8')).not.toContain('dawsha-http')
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
    const pipe = process.platform === 'win32' ? `\\\\.\\pipe\\dawsha-http-mcp-test-${process.pid}-${Date.now()}` : join(tmpdir(), `dh-mcp-${process.pid}-${Date.now()}.sock`)
    const server = startCliServer(request => bridge.handle(request), pipe)
    await new Promise<void>(done => server.once('listening', done))
    const child = spawn(process.execPath, ['build/dawsha-cli.cjs', '--http-mcp'], { cwd: process.cwd(), env: { ...process.env, DAWSHA_PIPE: pipe, DAWSHA_PANE_ID: 'pane', DAWSHA_PANE_TOKEN: identity.token }, stdio: ['pipe', 'pipe', 'pipe'] })
    let output = ''
    const answer = new Promise<string>((done, reject) => {
      child.stdout.on('data', chunk => { output += String(chunk); if (output.includes('\n')) done(output.split('\n')[0]) })
      child.once('error', reject)
    })
    child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'http_envs', arguments: {} } })}\n`)
    try {
      const response = JSON.parse(await answer)
      expect(JSON.parse(response.result.content[0].text)).toMatchObject({ ok: true, result: [{ id: 'env', name: 'Development' }] })
    } finally { child.kill(); await stopCliServer(server) }
  })
})
