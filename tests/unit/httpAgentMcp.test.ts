import { spawn } from 'node:child_process'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { syncHttpMcp } from '../../src/main/http/mcpRegistration'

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
})
