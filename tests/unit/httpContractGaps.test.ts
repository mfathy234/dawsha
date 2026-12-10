import { afterEach, expect, it } from 'vitest'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { createServer, type Server } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { HttpService } from '../../src/main/http/service'
import { HttpStorage } from '../../src/main/http/storage'
import { validateHttpCall } from '../../src/main/http/validation'
import { DEFAULT_HTTP_SETTINGS, type Collection, type HttpRequest, type HttpSettings } from '../../src/shared/http/types'
import { applyMove, dropPlacement } from '../../src/renderer/http/treeModel'
import { blankRequest } from '../../src/renderer/http/requestModel'

const dirs: string[] = []; const services: HttpService[] = []; const servers: Server[] = []
const cipher = { encryptString: (s: string) => Buffer.from(s), decryptString: (b: Buffer) => b.toString() }
const none = { preRequest: '', postResponse: '' }

async function setup(chosen: string | null = null) {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-gaps-')); dirs.push(dir)
  let settings: HttpSettings = structuredClone(DEFAULT_HTTP_SETTINGS)
  const service = new HttpService({ storage: new HttpStorage(join(dir, 'machine'), cipher), settings: () => settings, saveSettings: async s => { settings = s }, chooseSavePath: async () => chosen })
  services.push(service)
  const server = createServer((_req, res) => { res.setHeader('content-type', 'application/json'); res.end('{"items":[1,2,3]}') }); servers.push(server)
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  return { dir, service, url: `http://127.0.0.1:${(server.address() as { port: number }).port}/` }
}
const draft = (url: string): HttpRequest => ({ ...blankRequest('Call'), id: 'r1', url })

afterEach(async () => {
  await Promise.all(services.splice(0).map(s => s.close()))
  for (const server of servers.splice(0)) { server.closeAllConnections(); await new Promise<void>(r => server.close(() => r())) }
  await Promise.all(dirs.splice(0).map(d => rm(d, { recursive: true, force: true })))
})

it('records the pane of a person call and filters history by pane for people and agents', async () => {
  const { dir, service, url } = await setup()
  service.onApproval(list => { for (const item of list) void service.answerApproval(item.id, 'allow') })
  const base = { projectDir: dir, request: draft(url), collectionId: null, environmentId: null }
  await service.send({ ...base, caller: { kind: 'user', paneId: 'pane-a' } })
  await service.send({ ...base, caller: { kind: 'user' } })
  await service.send({ ...base, caller: { kind: 'agent', paneId: 'pane-a', agent: 'claude', title: 'T' } })
  const forPane = await service.history(dir, { paneId: 'pane-a' })
  expect(forPane.map(entry => entry.caller.kind).sort()).toEqual(['agent', 'user'])
  expect((await service.history(dir)).filter(entry => entry.paneId === null)).toHaveLength(1)
})

it('keeps the response of a call with its history entry, capped, and drops it when asked not to', async () => {
  const { dir, service, url } = await setup()
  const base = { projectDir: dir, request: draft(url), collectionId: null, environmentId: null, caller: { kind: 'user' } as const }
  await service.send(base)
  await service.send({ ...base, keepResponse: false })
  const [skipped, kept] = await service.history(dir)
  expect(await service.historyResponse(dir, skipped.id)).toBeNull()
  expect(await service.historyResponse(dir, kept.id)).toMatchObject({ status: 200, bodyText: '{"items":[1,2,3]}', truncated: false })
  expect(await service.historyResponse(dir, 'missing')).toBeNull()
  await service.clearHistory(dir)
  expect(await service.historyResponse(dir, kept.id)).toBeNull()
})

it('writes a saved file where the dialog chose and refuses response files it did not create', async () => {
  const { dir, service } = await setup()
  const target = join(dir, 'out.json')
  const chosen = await setup(target)
  expect(await chosen.service.saveFile({ purpose: 'run-results', suggestedName: '../run results.json', source: { text: '{"a":1}' } })).toBe('out.json')
  expect(await readFile(target, 'utf8')).toBe('{"a":1}')
  await expect(chosen.service.saveFile({ purpose: 'response-body', suggestedName: 'x', source: { bodyFile: join(dir, 'secret.txt') } })).rejects.toThrow('not available')
  expect(await service.saveFile({ purpose: 'run-results', suggestedName: 'x.json', source: { text: '{}' } })).toBeNull()
})

it('keeps the open tabs per workspace on this machine', async () => {
  const { dir, service } = await setup()
  expect(await service.loadTabs(dir)).toEqual({ tabs: [], activeId: null })
  const tab = { id: 'r1', draft: draft('http://x/'), baseline: null, collectionId: null, parentId: null }
  await service.saveTabs(dir, { tabs: [tab], activeId: 'r1' })
  expect(await service.loadTabs(dir)).toEqual({ tabs: [tab], activeId: 'r1' })
  expect(await service.loadTabs(null)).toEqual({ tabs: [], activeId: null })
})

it('creates a mock with saveMock and deletes it', async () => {
  const { dir, service } = await setup()
  await service.saveCollection(dir, { id: 'c', name: 'C', auth: { type: 'none' }, scripts: none, variables: [], order: [] })
  await service.saveMock(dir, { id: 'm', name: 'M', collectionId: 'c', port: 0, delayMs: 0, running: false })
  expect(await service.mocks(dir)).toHaveLength(1)
  await service.deleteMock(dir, 'm')
  expect(await service.mocks(dir)).toEqual([])
})

it('moves items to the same index the window computes for a drop', async () => {
  const { dir, service } = await setup()
  await service.saveCollection(dir, { id: 'c', name: 'C', auth: { type: 'none' }, scripts: none, variables: [], order: [] })
  await service.saveFolder(dir, 'c', null, { id: 'f', name: 'F', auth: { type: 'inherit' }, scripts: none, order: [] })
  for (const id of ['a', 'b', 'c2', 'd']) await service.saveRequest(dir, 'c', null, { ...blankRequest(id), id })
  await service.saveRequest(dir, 'c', 'f', { ...blankRequest('in'), id: 'in' })
  const cases: [string, string, 'before' | 'after' | 'into'][] = [['a', 'c2', 'after'], ['d', 'a', 'before'], ['b', 'f', 'into'], ['in', 'a', 'before'], ['a', 'd', 'after'], ['f', 'd', 'before']]
  for (const [item, target, where] of cases) {
    const collection = (await service.load(dir)).collections[0] as Collection
    const placement = dropPlacement(collection, item, target, where)!
    const expected = applyMove(collection, item, placement)
    await service.move(dir, 'c', item, placement.parentId, placement.index)
    const actual = (await service.load(dir)).collections[0]
    expect(actual.order).toEqual(expected.order)
    for (const [id, folder] of Object.entries(expected.folders)) expect(actual.folders[id].order).toEqual(folder.order)
  }
})

it('validates the new calls', () => {
  const tab = { id: 't', draft: draft('http://x'), baseline: null, collectionId: null, parentId: null }
  expect(() => validateHttpCall('saveTabs', [null, { tabs: [tab], activeId: 't' }])).not.toThrow()
  expect(() => validateHttpCall('saveTabs', [null, { tabs: [{ ...tab, draft: 5 }], activeId: null }])).toThrow('Invalid')
  expect(() => validateHttpCall('saveFile', [{ purpose: 'run-results', suggestedName: 'a.json', source: { text: '{}' } }])).not.toThrow()
  expect(() => validateHttpCall('saveFile', [{ purpose: 'run-results', suggestedName: 'a.json', source: { text: '{}', bodyFile: '/x' } }])).toThrow('Invalid')
  expect(() => validateHttpCall('saveFile', [{ purpose: 'anywhere', suggestedName: 'a', source: { text: '' } }])).toThrow('Invalid')
  expect(() => validateHttpCall('historyResponse', [null, 'h'])).not.toThrow()
  expect(() => validateHttpCall('deleteMock', [null, 'm'])).not.toThrow()
  expect(() => validateHttpCall('send', [{ projectDir: null, request: draft('http://x'), collectionId: null, environmentId: null, caller: { kind: 'user', paneId: 7 } }])).toThrow('Invalid')
})
