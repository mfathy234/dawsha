import { spawn } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { HttpMcpAttachments } from '../../src/main/http/mcpAttach'
import { startCliServer, stopCliServer } from '../../src/main/cliServer'
import type { CliRequest } from '../../src/shared/cli'
import { MISSION_DOCUMENT_BYTES, MISSION_DOCUMENT_CHARS, MISSION_REQUEST_BYTES } from '../../src/shared/missionLimits'

const entry = { command: 'C:\\app\\dawsha.exe', cliFile: 'C:\\app\\resources\\dawsha-cli.cjs' }

// A short /tmp path: macOS limits a socket path to 104 bytes and its per-user temp folder is long.
const testPipe = (): string => process.platform === 'win32' ? `\\\\.\\pipe\\dawsha-missions-mcp-test-${process.pid}-${Date.now()}` : `/tmp/dm-${process.pid}-${Date.now() % 1e6}.sock`

type Answer = { id: unknown; result?: any; error?: { code: number; message: string } }

/** Sends the lines to one dawsha-cli MCP process and returns one answer per line. */
async function talk(lines: string[], env: Record<string, string> = {}): Promise<Answer[]> {
  const child = spawn(process.execPath, ['build/dawsha-cli.cjs', '--missions-mcp'], { cwd: process.cwd(), env: { ...process.env, DAWSHA_PIPE: testPipe(), ...env }, stdio: ['pipe', 'pipe', 'pipe'] })
  let output = ''
  const answers = new Promise<Answer[]>((done, reject) => {
    child.stdout.on('data', chunk => {
      output += String(chunk)
      const complete = output.split('\n').slice(0, -1)
      if (complete.length >= lines.length) done(complete.map(line => JSON.parse(line) as Answer))
    })
    child.once('error', reject)
    child.once('exit', code => reject(new Error(`MCP exited ${code}`)))
  })
  child.stdin.write(lines.map(line => `${line}\n`).join(''))
  try { return await answers } finally { child.kill() }
}

const call = (id: number, name: string, args?: unknown): string => JSON.stringify({ jsonrpc: '2.0', id, method: 'tools/call', params: { name, arguments: args } })

async function withServer(run: (pipe: string, seen: CliRequest[]) => Promise<void>): Promise<void> {
  const seen: CliRequest[] = []
  const pipe = testPipe()
  const server = startCliServer(async request => { seen.push(request); return { ok: true, exit: 0, out: '{"ok":true}' } }, pipe)
  await new Promise<void>((done, reject) => { server.once('listening', done); server.once('error', reject) })
  try { await run(pipe, seen) } finally { await stopCliServer(server) }
}

describe('Missions MCP attachment', () => {
  async function withAttachments(flags: { http: boolean; missions: boolean }, run: (attachments: HttpMcpAttachments, dir: string) => Promise<void>): Promise<void> {
    const root = await mkdtemp(join(tmpdir(), 'dawsha-missions-attach-'))
    const dir = join(root, 'mcp')
    const attachments = new HttpMcpAttachments({ dir, enabled: () => flags.http, missionsEnabled: () => flags.missions, entrypoint: () => entry })
    try { await run(attachments, dir) } finally { await rm(root, { recursive: true, force: true }) }
  }
  const servers = async (dir: string, file: string) => JSON.parse(await readFile(join(dir, file), 'utf8')).mcpServers

  it('attaches only the missions server when HTTP access is off', async () => {
    await withAttachments({ http: false, missions: true }, async (attachments, dir) => {
      expect(attachments.prepare({ agent: 'claude', id: 'p1' }).args).toEqual([`--mcp-config=${join(dir, 'p1-claude.json')}`])
      const config = await servers(dir, 'p1-claude.json')
      expect(Object.keys(config)).toEqual(['dawsha-missions'])
      expect(config['dawsha-missions']).toEqual({ type: 'stdio', command: entry.command, args: [entry.cliFile, '--missions-mcp'], env: { ELECTRON_RUN_AS_NODE: '1' } })
      const codex = attachments.prepare({ agent: 'codex', id: 'p2' }).args
      expect(codex.filter(arg => arg === '-c')).toHaveLength(6)
      expect(codex.join(' ')).not.toContain('dawsha-http')
      expect(codex).toContain('mcp_servers.dawsha-missions.env_vars=["DAWSHA_PANE_ID","DAWSHA_PANE_TOKEN","DAWSHA_PIPE"]')
      expect(attachments.prepare({ agent: 'shell', id: 'p3' })).toEqual({ args: [], env: {} })
      expect(existsSync(join(dir, 'p3-shell.json'))).toBe(false)
    })
  })

  it('attaches both servers when both kinds of access are on', async () => {
    await withAttachments({ http: true, missions: true }, async (attachments, dir) => {
      attachments.prepare({ agent: 'claude', id: 'p1' })
      expect(Object.keys(await servers(dir, 'p1-claude.json'))).toEqual(['dawsha-http', 'dawsha-missions'])
      expect(attachments.prepare({ agent: 'codex', id: 'p2' }).args.filter(arg => arg === '-c')).toHaveLength(12)
    })
  })

  it('leaves missions out unless it is turned on', async () => {
    await withAttachments({ http: true, missions: false }, async (attachments, dir) => {
      attachments.prepare({ agent: 'claude', id: 'p1' })
      expect(Object.keys(await servers(dir, 'p1-claude.json'))).toEqual(['dawsha-http'])
    })
  })
})

describe('Missions MCP stdio', () => {
  it('lists only the mission tools', async () => {
    const [answer] = await talk([JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/list' })])
    expect(answer.result.tools.map((tool: { name: string }) => tool.name)).toEqual(['missions_list', 'missions_status', 'missions_draft'])
    for (const tool of answer.result.tools) {
      expect(tool.inputSchema.additionalProperties).toBe(false)
      expect(JSON.stringify(tool.inputSchema)).not.toContain('project')
    }
  })

  it('sends each tool over the pane pipe with the pane credentials', async () => {
    await withServer(async (pipe, seen) => {
      const env = { DAWSHA_PIPE: pipe, DAWSHA_PANE_ID: 'pane', DAWSHA_PANE_TOKEN: 'secret-token' }
      const document = '# Docs\n- Update README.md'
      for (const line of [call(1, 'missions_list'), call(2, 'missions_status', { id: 'abc-123' }), call(3, 'missions_draft', { document })]) {
        const [answer] = await talk([line], env)
        expect(answer.result).toEqual({ content: [{ type: 'text', text: '{"ok":true}' }], isError: false })
        expect(JSON.stringify(answer)).not.toContain('secret-token')
      }
      expect(seen.map(request => request.args)).toEqual([['missions', 'list'], ['missions', 'status', 'abc-123'], ['missions', 'draft', document]])
      for (const request of seen) expect(request.pane).toEqual({ id: 'pane', token: 'secret-token' })
    })
  })

  it('passes documents at the character and byte limits', async () => {
    await withServer(async (pipe, seen) => {
      // 64,000 characters, 64,000 two-byte characters that make exactly 128,000 bytes, and the worst JSON escaping of 6 bytes per character.
      const documents = ['a'.repeat(64000), 'é'.repeat(64000), '\u0001'.repeat(64000)]
      for (const [index, document] of documents.entries()) {
        const [answer] = await talk([call(index, 'missions_draft', { document })], { DAWSHA_PIPE: pipe })
        expect(answer.error).toBeUndefined()
      }
      expect(seen.map(request => request.args[2])).toEqual(documents)
    })
  })

  it('uses the same limits as the app', () => {
    const cli = readFileSync('build/dawsha-cli.cjs', 'utf8')
    expect(cli).toContain(`const MISSION_DOCUMENT_MAX_CHARS = ${MISSION_DOCUMENT_CHARS}`)
    expect(cli).toContain(`const MISSION_DOCUMENT_MAX_BYTES = ${MISSION_DOCUMENT_BYTES}`)
    expect(cli).toContain(`const PIPE_REQUEST_MAX = ${MISSION_REQUEST_BYTES / 1024} * 1024`)
  })

  it('refuses unknown tools and malformed arguments before they reach the pipe', async () => {
    await withServer(async (pipe, seen) => {
      const lines = [
        call(1, 'http_send', { request: 'https://example.test' }),
        call(2, 'constructor'),
        call(3, 'missions_approve', { id: 'abc' }),
        call(4, 'missions_status', {}),
        call(5, 'missions_status', { id: '../etc' }),
        call(6, 'missions_list', { extra: true }),
        call(7, 'missions_list', []),
        call(8, 'missions_draft', { document: ' ' }),
        call(9, 'missions_draft', { document: ['x'] }),
        call(10, 'missions_draft', { document: 'x', projectIds: ['a'] }),
        call(11, 'missions_draft', { document: 'a'.repeat(64001) }),
        // Under the character limit, over 128,000 UTF-8 bytes.
        call(12, 'missions_draft', { document: '€'.repeat(42667) }),
        call(13, 'missions_draft', { document: '' }),
        call(14, 'mission_list'),
        'null',
        '[1]',
        '{not json'
      ]
      const answers = await talk(lines, { DAWSHA_PIPE: pipe })
      for (const answer of answers) expect(answer.error?.code).toBe(-32602)
      expect(seen).toEqual([])
    })
  })

  it('does not start the app when it is closed', async () => {
    const [answer] = await talk([call(1, 'missions_list')])
    expect(answer.error?.message).toBe('Dawsha is not running.')
  })

  it('does not start the app for the missions command either', async () => {
    const child = spawn(process.execPath, ['build/dawsha-cli.cjs', 'missions', 'list'], { cwd: process.cwd(), env: { ...process.env, DAWSHA_PIPE: testPipe(), DAWSHA_EXE: 'must-not-be-started' }, stdio: ['ignore', 'pipe', 'pipe'] })
    let output = ''
    child.stdout.on('data', chunk => { output += String(chunk) })
    const code = await new Promise<number | null>((done, reject) => { child.once('error', reject); child.once('close', done) })
    expect(code).toBe(1)
    expect(JSON.parse(output)).toEqual({ ok: false, error: { code: 'unavailable', message: 'Dawsha is not running.' } })
  })
})
