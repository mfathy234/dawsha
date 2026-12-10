import { afterEach, expect, it } from 'vitest'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { WebSocketServer } from 'ws'
import { HttpService } from '../../src/main/http/service'
import { HttpStorage } from '../../src/main/http/storage'
import { DEFAULT_HTTP_SETTINGS, type HttpRequest } from '../../src/shared/http/types'
import { redactResponseFile } from '../../src/main/http/responseFiles'

const dirs: string[] = []; const services: HttpService[] = []
async function setup() {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-additional-')); dirs.push(dir)
  const service = new HttpService({ storage: new HttpStorage(join(dir, 'machine'), { encryptString: value => Buffer.from(value), decryptString: value => value.toString() }), settings: () => DEFAULT_HTTP_SETTINGS, saveSettings: async () => undefined })
  services.push(service); return { dir, service }
}
const request = (url: string): HttpRequest => ({ id: 'r', name: 'Socket', kind: 'websocket', method: 'GET', url, params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] })
afterEach(async () => { await Promise.all(services.splice(0).map(s => s.close())); await Promise.all(dirs.splice(0).map(d => rm(d, { recursive: true, force: true }))) })

it('connects, sends and closes WebSockets while masking message events', async () => {
  const { dir, service } = await setup()
  await service.saveGlobals(dir, [{ key: 'token', type: 'secret', currentValue: 'ws-private', sharedValue: '', enabled: true }])
  const server = new WebSocketServer({ host: '127.0.0.1', port: 0 })
  await new Promise<void>(resolve => server.once('listening', resolve))
  server.on('connection', socket => socket.on('message', message => socket.send(message)))
  const address = server.address() as { port: number }
  const events: string[] = []
  const open = new Promise<void>(resolve => service.onWsEvent(event => { events.push(event.text); if (event.kind === 'open') resolve() }))
  const message = new Promise<string>(resolve => service.onWsEvent(event => { if (event.kind === 'message-in') resolve(event.text) }))
  const closed = new Promise<void>(resolve => service.onWsEvent(event => { if (event.kind === 'close') resolve() }))
  try {
    const id = await service.wsConnect(dir, request(`ws://127.0.0.1:${address.port}`), null)
    await open; await service.wsSend(id, 'echo ws-private'); expect(await message).not.toContain('ws-private')
    await service.wsClose(id); await closed; expect(events.join(' ')).not.toContain('ws-private')
  } finally { await new Promise<void>(resolve => server.close(() => resolve())) }
})
it('redacts encoded secrets across large response-file chunks', async () => {
  const { dir } = await setup(); const file = join(dir, 'response.body')
  const secret = 'a/b c'
  await writeFile(file, `${'x'.repeat(65534)}${encodeURI(secret)}|${encodeURIComponent(secret)}|${secret}`)
  await redactResponseFile(file, [secret])
  const text = await readFile(file, 'utf8')
  expect(text).not.toContain(secret); expect(text).not.toContain(encodeURI(secret)); expect(text).not.toContain(encodeURIComponent(secret))
})
it('keeps pasted curl credentials independent and resolves them for secret-inclusive snippets', async () => {
  const { dir, service } = await setup()
  const first = await service.parseCurl("curl https://example.test -H 'Authorization: Bearer first-private'")
  const second = await service.parseCurl("curl https://example.test -H 'Authorization: Bearer second-private'")
  expect(first.ok && second.ok).toBe(true)
  if (first.ok && second.ok) {
    expect(await service.snippet(dir, first.request, null, 'curl', true)).toContain('first-private')
    expect(await service.snippet(dir, second.request, null, 'curl', true)).toContain('second-private')
    expect(await service.snippet(dir, first.request, null, 'curl', false)).not.toContain('first-private')
  }
})
it('imports every Bruno request from a folder', async () => {
  const { dir, service } = await setup()
  const a = 'meta {\n  name: One\n}\nget {\n  url: https://example.test/one\n}\n'
  const b = 'meta {\n  name: Two\n}\npost {\n  url: https://example.test/two\n}\n'
  await writeFile(join(dir, 'one.bru'), a); await writeFile(join(dir, 'two.bru'), b)
  const result = await service.importFrom(dir, 'bruno', { file: dir })
  expect(result.requests).toBe(2)
})
