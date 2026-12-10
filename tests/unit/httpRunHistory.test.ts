import { afterEach, expect, it } from 'vitest'
import { mkdir, mkdtemp, readFile, readdir, rm } from 'node:fs/promises'
import { createServer, type Server } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { HttpService } from '../../src/main/http/service'
import { HttpStorage } from '../../src/main/http/storage'
import { describeVariables } from '../../src/main/http/describeVariables'
import { DEFAULT_HTTP_SETTINGS, type HttpRequest, type HttpSettings, type RunProgress, type Workspace } from '../../src/shared/http/types'

const dirs: string[] = []
const services: HttpService[] = []
const servers: Server[] = []
const cipher = { encryptString: (value: string) => Buffer.from(value), decryptString: (value: Buffer) => value.toString() }

async function setup(overrides: Partial<HttpSettings> = {}) {
  const root = await mkdtemp(join(tmpdir(), 'dawsha-http-history-')); dirs.push(root)
  const project = join(root, 'project'); const appData = join(root, 'appdata')
  await mkdir(project, { recursive: true })
  const settings: HttpSettings = { ...structuredClone(DEFAULT_HTTP_SETTINGS), ...overrides }
  const service = new HttpService({ storage: new HttpStorage(appData, cipher), settings: () => settings, saveSettings: async () => undefined })
  services.push(service)
  const server = createServer((_req, res) => { res.setHeader('content-type', 'application/json'); res.end('{"marker":"BODY-MARKER-77"}') }); servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  const url = `http://127.0.0.1:${(server.address() as { port: number }).port}/thing`
  return { root, project, appData, service, url }
}

const request = (url: string, id = 'r'): HttpRequest => ({ id, name: 'Request', kind: 'http', method: 'GET', url, params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: "pm.test('ok', () => pm.response.to.have.status(200))" }, settings: {}, examples: [] })

async function files(dir: string): Promise<string[]> {
  const out: string[] = []
  for (const entry of await readdir(dir, { withFileTypes: true }).catch(() => [])) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) out.push(...await files(path)); else out.push(path)
  }
  return out
}

afterEach(async () => {
  await Promise.all(services.splice(0).map(service => service.close()))
  for (const server of servers.splice(0)) { server.closeAllConnections(); await new Promise<void>(resolve => server.close(() => resolve())) }
  await Promise.all(dirs.splice(0).map(dir => rm(dir, { recursive: true, force: true })))
})

it('keeps the full stored response in app data and nothing of it under the project folder', async () => {
  const { project, appData, service, url } = await setup()
  const result = await service.send({ projectDir: project, request: request(url), collectionId: null, environmentId: null, caller: { kind: 'user' } })
  expect(result.ok).toBe(true)
  const [entry] = await service.history(project)
  const stored = await service.historyResponse(project, entry.id)
  expect(stored?.bodyText).toContain('BODY-MARKER-77')
  expect(stored?.timing?.totalMs).toBeGreaterThanOrEqual(0)
  expect(stored?.tests).toEqual([{ name: 'ok', passed: true }])
  expect(stored?.sent?.url).toBe(url)
  for (const file of await files(project)) expect(await readFile(file, 'utf8')).not.toContain('BODY-MARKER-77')
  expect((await files(project)).filter(file => /history|response|current\.json/i.test(file))).toEqual([])
  expect((await files(join(appData, 'http'))).some(file => file.includes('responses'))).toBe(true)
})

it('keeps as many stored responses as the history limit and drops older ones', async () => {
  const { project, appData, service, url } = await setup({ historyLimit: 3 })
  for (let index = 0; index < 5; index++) await service.send({ projectDir: project, request: request(url), collectionId: null, environmentId: null, caller: { kind: 'user' } })
  const history = await service.history(project)
  expect(history).toHaveLength(3)
  for (const entry of history) expect(await service.historyResponse(project, entry.id)).not.toBeNull()
  expect((await files(appData)).filter(file => file.includes('responses'))).toHaveLength(3)
  await service.clearHistory(project)
  expect((await files(appData)).filter(file => file.includes('responses'))).toHaveLength(0)
})

it('keeps past runner runs with their result table and tags their history entries', async () => {
  const { project, service, url } = await setup()
  await service.saveCollection(project, { id: 'c', name: 'Demo', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [] })
  await service.saveRequest(project, 'c', null, request(url, 'one'))
  const finished = new Promise<RunProgress>(resolve => service.onRunProgress(progress => { if (progress.done) resolve(progress) }))
  const runId = await service.startRun({ projectDir: project, collectionId: 'c', folderId: null, requestIds: ['one'], environmentId: null, iterations: 2, delayMs: 0, dataFile: null, stopOnFailure: false, keepVariables: false })
  await finished
  const runs = await service.listRuns(project)
  expect(runs).toHaveLength(1)
  expect(runs[0]).toMatchObject({ runId, collectionName: 'Demo', iterations: 2 })
  expect(runs[0].progress.steps).toHaveLength(2)
  expect((await service.getRun(project, runId))?.progress.done).toBe(true)
  expect(await service.getRun(project, 'missing')).toBeNull()
  expect((await service.history(project)).every(entry => entry.runId === runId)).toBe(true)
})

it('describes variables without ever returning a secret value', () => {
  const workspace: Workspace = {
    projectDir: null,
    collections: [{ id: 'c', name: 'C', dir: '', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [{ key: 'page', value: '2', enabled: true }], order: [], folders: {}, requests: {} }],
    environments: [{ id: 'e', name: 'Local', variables: [{ key: 'host', type: 'default', sharedValue: 'a', currentValue: 'localhost', enabled: true }, { key: 'apiKey', type: 'secret', sharedValue: '', currentValue: 'hunter2', enabled: true }] }],
    globals: [{ key: 'host', type: 'default', sharedValue: 'g', currentValue: 'global-host', enabled: true }, { key: 'region', type: 'default', sharedValue: 'eu', currentValue: '', enabled: true }],
    activeEnvironmentId: 'e'
  }
  const info = describeVariables(workspace, 'c', 'e', ['host', 'apiKey', 'page', 'region', '$guid', 'nope', 'host'])
  expect(info).toEqual([
    { name: 'host', value: 'localhost', secret: false, source: 'environment' },
    { name: 'apiKey', value: null, secret: true, source: 'environment' },
    { name: 'page', value: '2', secret: false, source: 'collection' },
    { name: 'region', value: 'eu', secret: false, source: 'globals' },
    { name: '$guid', value: null, secret: false, source: 'built-in' },
    { name: 'nope', value: null, secret: false, source: 'unset' }
  ])
  expect(JSON.stringify(info)).not.toContain('hunter2')
})
