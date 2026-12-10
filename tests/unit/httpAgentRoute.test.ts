import { afterEach, expect, it, vi } from 'vitest'
import { mkdtemp, rm } from 'node:fs/promises'
import { createServer, type Server } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { HttpAgentBridge } from '../../src/main/http/agentBridge'
import { HttpService } from '../../src/main/http/service'
import { HttpStorage } from '../../src/main/http/storage'
import { PaneRegistry } from '../../src/main/paneRegistry'
import { startCliServer, stopCliServer } from '../../src/main/cliServer'
import { connect } from 'node:net'
import { CliRunner } from '../../src/main/cliRunner'
import type { CliReply, CliRequest } from '../../src/shared/cli'
import { DEFAULT_HTTP_SETTINGS, type HttpSettings } from '../../src/shared/http/types'

vi.mock('electron', () => ({ ipcMain: { on: vi.fn(), handle: vi.fn() }, app: { getPath: () => '' } }))

const dirs: string[] = []; const services: HttpService[] = []; const servers: Server[] = []
const cipher = { encryptString: (s: string) => Buffer.from(s), decryptString: (b: Buffer) => b.toString() }
afterEach(async () => {
  await Promise.all(services.splice(0).map(s => s.close()))
  for (const server of servers.splice(0)) { server.closeAllConnections(); await new Promise<void>(r => server.close(() => r())) }
  await Promise.all(dirs.splice(0).map(d => rm(d, { recursive: true, force: true })))
})

async function route(overrides: Partial<HttpSettings> = {}) {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-route-')); dirs.push(dir)
  let settings: HttpSettings = { ...structuredClone(DEFAULT_HTTP_SETTINGS), agentAccess: 'ask-writes', ...overrides }
  const service = new HttpService({ storage: new HttpStorage(join(dir, 'machine'), cipher), settings: () => settings, saveSettings: async s => { settings = s } })
  services.push(service)
  const hits: string[] = []
  const target = createServer((req, res) => { hits.push(req.url ?? ''); res.end('ok') }); servers.push(target)
  await new Promise<void>(resolve => target.listen(0, '127.0.0.1', resolve))
  const port = (target.address() as { port: number }).port
  const panes = new PaneRegistry()
  const identity = panes.register({ paneId: 'pane', ptyId: 'pty', agent: 'claude', cwd: dir })
  const bridge = new HttpAgentBridge({ api: service, panes, settings: () => settings, startRun: (config, caller) => service.startAgentRun(config, caller), approveMutation: input => service.approvalManager.authorize(input) })
  const runner = new CliRunner(() => null)
  runner.useHttp(request => bridge.handle(request))
  const pipe = process.platform === 'win32' ? `\\\\.\\pipe\\dawsha-route-${process.pid}-${Date.now()}` : `/tmp/dr-${process.pid}-${Date.now() % 1e6}.sock`
  const server = startCliServer(request => runner.execute(request), pipe)
  await new Promise<void>((done, reject) => { server.once('listening', done); server.once('error', reject) })
  const send = (...args: string[]) => sendToCli({ args: ['http', ...args], cwd: dir, pane: { id: 'pane', token: identity.token } }, pipe)
  return { dir, service, hits, port, send, stop: () => stopCliServer(server), setSettings: (next: Partial<HttpSettings>) => { settings = { ...settings, ...next } } }
}
function sendToCli(request: CliRequest, pipe: string): Promise<CliReply> {
  return new Promise((done, reject) => {
    const socket = connect(pipe); let text = ''
    socket.setEncoding('utf8'); socket.on('error', reject)
    socket.on('data', chunk => { text += chunk }); socket.on('end', () => done(JSON.parse(text) as CliReply))
    socket.write(`${JSON.stringify(request)}\n`)
  })
}
const tick = () => new Promise(resolve => setTimeout(resolve, 150))

it('asks before a raw GET to a host no saved request uses', async () => {
  const { service, hits, port, send, stop } = await route()
  const pending = send('send', `curl http://127.0.0.1:${port}/get?from=test`)
  await tick()
  try {
    expect(hits).toEqual([])
    expect(service.approvalManager.list()).toHaveLength(1)
    await service.answerApproval(service.approvalManager.list()[0].id, 'deny')
    expect(JSON.parse((await pending).out)).toMatchObject({ ok: false, error: { code: 'denied' } })
  } finally { await stop() }
})

it.each([
  ['curl https://httpbin.org/get?from=dawsha-test'],
  ['GET https://httpbin.org/get?from=dawsha-test'],
  ['curl -s "https://httpbin.org/get?from=dawsha-test"']
])('asks for the unsaved host in %s', async target => {
  const { service, send, stop } = await route()
  const pending = send('send', target)
  await tick()
  try {
    expect(service.approvalManager.list()).toHaveLength(1)
    await service.answerApproval(service.approvalManager.list()[0].id, 'deny')
    await pending
  } finally { await stop() }
})

it('asks when a raw request uses a stored secret, even to a known host', async () => {
  const { dir, service, port, send, stop } = await route()
  await service.saveGlobals(dir, [{ key: 'api_token', type: 'secret', sharedValue: '', currentValue: 'sekret-value-123', enabled: true }])
  const pending = send('send', `GET http://127.0.0.1:${port}/?k={{api_token}}`)
  await tick()
  try {
    expect(service.approvalManager.list()).toHaveLength(1)
    expect(JSON.stringify(service.approvalManager.list())).not.toContain('sekret-value-123')
    await service.answerApproval(service.approvalManager.list()[0].id, 'deny')
    await pending
  } finally { await stop() }
})

it('refuses local file uploads in an agent curl before anything is sent', async () => {
  const { hits, port, send, stop } = await route()
  try {
    expect(JSON.parse((await send('send', `curl http://127.0.0.1:${port}/ --data-binary @/etc/passwd`)).out)).toMatchObject({ ok: false, error: { code: 'bad_request' } })
    expect(hits).toEqual([])
  } finally { await stop() }
})

it('still asks for a raw write to a new host in a trusted environment, and lets a raw GET to a saved host through', async () => {
  const { dir, service, hits, port, send, stop, setSettings } = await route()
  await service.saveCollection(dir, { id: 'c', name: 'Demo', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [] })
  await service.saveRequest(dir, 'c', null, { id: 'known', name: 'Known', kind: 'http', method: 'GET', url: `http://127.0.0.1:${port}/known`, params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] })
  const env = { id: 'e', name: 'Local', variables: [] }
  await service.saveEnvironment(dir, env)
  setSettings({ trustedWriteEnvironments: ['e'] })
  try {
    expect(JSON.parse((await send('send', `GET http://127.0.0.1:${port}/other`, '--env', 'Local')).out)).toMatchObject({ ok: true })
    expect(hits).toEqual(['/other'])
    const pending = send('send', 'POST http://example.invalid/x', '--env', 'Local', '--data', 'x')
    await tick()
    expect(service.approvalManager.list()).toHaveLength(1)
    await service.answerApproval(service.approvalManager.list()[0].id, 'deny')
    await pending
  } finally { await stop() }
})

it('lists the owner quick sends and the agent calls of one pane under the same folder', async () => {
  const { dir, service, port, send, stop } = await route({ agentAccess: 'never-ask' })
  const target = { id: 'quick', name: 'Quick', kind: 'http' as const, method: 'POST' as const, url: `http://127.0.0.1:${port}/mine`, params: [], pathVariables: [], headers: [], body: { type: 'none' as const }, auth: { type: 'none' as const }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] }
  try {
    await send('send', `GET http://127.0.0.1:${port}/agent`)
    await service.send({ projectDir: dir, request: target, collectionId: null, environmentId: null, caller: { kind: 'user', paneId: 'pane' } })
    const entries = await service.history(dir, { paneId: 'pane' })
    expect(entries.map(entry => entry.caller.kind).sort()).toEqual(['agent', 'user'])
    expect(await service.history(dir, { paneId: 'other' })).toEqual([])
  } finally { await stop() }
})
