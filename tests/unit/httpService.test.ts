import { afterEach, expect, it } from 'vitest'
import { mkdtemp, readFile, rm, stat } from 'node:fs/promises'
import { createServer, type Server } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { HttpService } from '../../src/main/http/service'
import { HttpStorage } from '../../src/main/http/storage'
import { DEFAULT_HTTP_SETTINGS, type HttpSettings, type HttpRequest } from '../../src/shared/http/types'

const dirs: string[] = []; const services: HttpService[] = []; const servers: Server[] = []
const cipher = { encryptString: (s: string) => Buffer.from(s), decryptString: (b: Buffer) => b.toString() }
async function setup() {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-service-')); dirs.push(dir)
  let settings: HttpSettings = structuredClone(DEFAULT_HTTP_SETTINGS)
  const service = new HttpService({ storage: new HttpStorage(join(dir, 'machine'), cipher), settings: () => settings, saveSettings: async s => { settings = s } })
  services.push(service); return { dir, service }
}
const request = (url: string): HttpRequest => ({ id: 'r', name: 'Request', kind: 'http', method: 'GET', url, params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] })
afterEach(async () => { await Promise.all(services.splice(0).map(s => s.close())); for (const server of servers.splice(0)) { server.closeAllConnections(); await new Promise<void>(r => server.close(() => r())) }; await Promise.all(dirs.splice(0).map(d => rm(d, { recursive: true, force: true }))) })
it('implements CRUD, moves requests, rejects cycles and preserves secret values after masked saves', async () => {
  const { dir, service } = await setup()
  await service.saveCollection(dir, { id: 'c', name: 'Demo', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [] })
  await service.saveFolder(dir, 'c', null, { id: 'f', name: 'Folder', auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: [] })
  await service.saveRequest(dir, 'c', null, request('http://localhost'))
  await service.move(dir, 'c', 'r', 'f', 0)
  expect((await service.load(dir)).collections[0].folders.f.order).toEqual(['r'])
  await expect(service.move(dir, 'c', 'f', 'f', 0)).rejects.toThrow()
  await service.saveEnvironment(dir, { id: 'e', name: 'Local', variables: [{ key: 'token', type: 'secret', sharedValue: '', currentValue: 'private-token', enabled: true }] })
  const publicEnv = (await service.load(dir)).environments[0]
  expect(publicEnv.variables[0].currentValue).toBe('')
  await service.saveEnvironment(dir, publicEnv)
  expect(await service.revealSecret(dir, 'e', 'token')).toBe('private-token')
  await service.deleteFolder(dir, 'c', 'f')
  expect((await service.load(dir)).collections[0].requests).toEqual({})
})
it('masks echoed secrets in responses, cookies, sent metadata and history', async () => {
  const { dir, service } = await setup()
  const server = createServer((_req, res) => { res.setHeader('set-cookie', 'token=secret-value'); res.end('secret-value') }); servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve)); const address = server.address() as { port: number }
  await service.saveGlobals(dir, [{ key: 'token', type: 'secret', sharedValue: '', currentValue: 'secret-value', enabled: true }])
  const result = await service.send({ projectDir: dir, request: request(`http://127.0.0.1:${address.port}/?key={{token}}`), collectionId: null, environmentId: null, caller: { kind: 'user' } })
  expect(result.ok).toBe(true); expect(JSON.stringify(result)).not.toContain('secret-value')
  expect(JSON.stringify(await service.history(dir))).not.toContain('secret-value')
  expect(JSON.stringify(await service.cookies(dir))).not.toContain('secret-value')
})
it('skips imported scripts until this machine trusts the collection', async () => {
  const { dir, service } = await setup()
  await service.importFrom(dir, 'postman-collection', { text: JSON.stringify({ info: { name: 'Imported' }, item: [{ name: 'One', event: [{ listen: 'prerequest', script: { exec: ['throw new Error("untrusted script ran")'] } }], request: { method: 'GET', url: 'http://127.0.0.1:1' } }] }) })
  const workspace = await service.load(dir); const collection = workspace.collections[0]
  const result = await service.send({ projectDir: dir, request: Object.values(collection.requests)[0], collectionId: collection.id, environmentId: null, caller: { kind: 'user' } })
  expect(result.ok).toBe(false)
  if (!result.ok) { expect(result.code).not.toBe('script_error'); expect(result.logs.some(l => l.text.includes('not trusted'))).toBe(true) }
})
it('requires write approval for GraphQL even when the saved method is GET', async () => {
  const { dir, service } = await setup()
  const input = request('http://127.0.0.1:1/graphql'); input.kind = 'graphql'
  const pending = new Promise<string>(resolve => service.onApproval(list => { if (list.length) resolve(list[0].id) }))
  const sending = service.send({ projectDir: dir, request: input, collectionId: null, environmentId: null, caller: { kind: 'agent', paneId: 'p', agent: 'codex', title: 'Agent' } })
  const approval = await Promise.race([pending, sending.then(() => 'missing')])
  expect(approval).not.toBe('missing')
  await service.answerApproval(approval, 'deny')
  expect(await sending).toMatchObject({ ok: false, code: 'denied' })
})
it('masks cookie values newly issued by a server and later sent from the jar', async () => {
  const { dir, service } = await setup()
  const server = createServer((_req, res) => { res.setHeader('set-cookie', 'sid=new-session-credential; HttpOnly'); res.end('ok') }); servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve)); const address = server.address() as { port: number }
  for (let n = 0; n < 2; n++) {
    const result = await service.send({ projectDir: dir, request: request(`http://127.0.0.1:${address.port}`), collectionId: null, environmentId: null, caller: { kind: 'user' } })
    expect(JSON.stringify(result)).not.toContain('new-session-credential')
  }
})
it('masks secrets first discovered by post-response scripts', async () => {
  const { dir, service } = await setup()
  const server = createServer((_req, res) => res.end('{"access_token":"new-generated-credential"}')); servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve)); const address = server.address() as { port: number }
  const input = request(`http://127.0.0.1:${address.port}`)
  input.scripts.postResponse = 'pm.globals.set("access_token", pm.response.json().access_token); console.log(pm.globals.get("access_token"));'
  const result = await service.send({ projectDir: dir, request: input, collectionId: null, environmentId: null, caller: { kind: 'user' } })
  expect(result.ok).toBe(true); expect(JSON.stringify(result)).not.toContain('new-generated-credential')
  expect(await service.revealSecret(dir, 'globals', 'access_token')).toBe('new-generated-credential')
})
it('masks capped response files and removes them when history is cleared', async () => {
  const { dir, service } = await setup()
  await service.saveSettings({ ...await service.settings(), bodyCapBytes: 16 })
  await service.saveGlobals(dir, [{ key: 'token', type: 'secret', sharedValue: '', currentValue: 'file-private', enabled: true }])
  const server = createServer((_req, res) => res.end(`prefix-${'x'.repeat(65520)}file-private-end`)); servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve)); const address = server.address() as { port: number }
  const result = await service.send({ projectDir: dir, request: request(`http://127.0.0.1:${address.port}`), collectionId: null, environmentId: null, caller: { kind: 'user' } })
  expect(result.ok).toBe(true)
  if (result.ok) {
    expect(result.response.bodyText).toBeNull(); const file = result.response.bodyFile!
    expect(await readFile(file, 'utf8')).not.toContain('file-private')
    await service.clearHistory(dir); await expect(stat(file)).rejects.toMatchObject({ code: 'ENOENT' })
  }
})
it('uses local script variables before environment values on the outgoing request', async () => {
  const { dir, service } = await setup()
  const server = createServer((req, res) => res.end(req.url)); servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve)); const address = server.address() as { port: number }
  await service.saveEnvironment(dir, { id: 'env', name: 'Local', variables: [{ key: 'id', type: 'default', sharedValue: 'env', currentValue: 'env', enabled: true }] })
  const input = request(`http://127.0.0.1:${address.port}/{{id}}`); input.scripts.preRequest = 'pm.variables.set("id", "script");'
  const result = await service.send({ projectDir: dir, request: input, collectionId: null, environmentId: 'env', variables: { id: 'data' }, caller: { kind: 'user' } })
  expect(result).toMatchObject({ ok: true, response: { bodyText: '/script' } })
})
it('isolates runner variables and preserves edits made while the runner is waiting', async () => {
  const { dir, service } = await setup()
  let release!: () => void
  const hit = new Promise<void>(resolve => {
    const server = createServer((_req, res) => { release = () => res.end('ok'); resolve() }); servers.push(server)
  })
  await new Promise<void>(resolve => servers.at(-1)!.listen(0, '127.0.0.1', resolve)); const address = servers.at(-1)!.address() as { port: number }
  await service.saveEnvironment(dir, { id: 'env', name: 'Before', variables: [{ key: 'id', type: 'default', sharedValue: 'before', currentValue: 'before', enabled: true }] })
  await service.saveCollection(dir, { id: 'c', name: 'Demo', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [] })
  const input = request(`http://127.0.0.1:${address.port}`); input.scripts.preRequest = 'pm.environment.set("id", "runner");'
  await service.saveRequest(dir, 'c', null, input)
  const done = new Promise<void>(resolve => service.onRunProgress(progress => { if (progress.done) resolve() }))
  await service.startRun({ projectDir: dir, collectionId: 'c', folderId: null, requestIds: ['r'], environmentId: 'env', iterations: 1, delayMs: 0, dataFile: null, stopOnFailure: true, keepVariables: false })
  await hit
  await service.saveEnvironment(dir, { id: 'env', name: 'Edited', variables: [{ key: 'id', type: 'default', sharedValue: 'edited', currentValue: 'edited', enabled: true }] })
  release(); await done
  expect((await service.load(dir)).environments[0]).toMatchObject({ name: 'Edited', variables: [{ currentValue: 'edited' }] })
})
it('imports duplicate environment secret names without overwriting existing credentials', async () => {
  const { dir, service } = await setup()
  await service.saveGlobals(dir, [{ key: 'token', type: 'secret', sharedValue: '', currentValue: 'existing-token', enabled: true }])
  await service.importFrom(dir, 'postman-dump', { text: JSON.stringify({ collections: [{ info: { name: 'Demo' }, auth: { type: 'bearer', bearer: [{ key: 'token', value: 'imported-token' }] }, item: [] }], environments: [{ name: 'A', values: [{ key: 'password', value: 'first-password' }] }, { name: 'B', values: [{ key: 'password', value: 'second-password' }] }] }) })
  const workspace = await service.load(dir)
  expect(await service.revealSecret(dir, 'globals', 'token')).toBe('existing-token')
  expect(await service.revealSecret(dir, workspace.environments.find(e => e.name === 'A')!.id, 'password')).toBe('first-password')
  expect(await service.revealSecret(dir, workspace.environments.find(e => e.name === 'B')!.id, 'password')).toBe('second-password')
})
