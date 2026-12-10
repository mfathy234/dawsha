import { afterEach, expect, it } from 'vitest'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { HttpService } from '../../src/main/http/service'
import { HttpStorage } from '../../src/main/http/storage'
import { DEFAULT_HTTP_SETTINGS, type Caller, type HttpRequest, type HttpSettings, type SendResult } from '../../src/shared/http/types'

const dirs: string[] = []; const services: HttpService[] = []
const cipher = { encryptString: (s: string) => Buffer.from(s), decryptString: (b: Buffer) => b.toString() }
const agent: Caller = { kind: 'agent', paneId: 'p', agent: 'codex', title: 'Agent' }
const user: Caller = { kind: 'user' }
const noScripts = { preRequest: '', postResponse: '' }
const request = (preRequest: string): HttpRequest => ({ id: 'r', name: 'Request', kind: 'http', method: 'GET', url: 'http://127.0.0.1:1', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest, postResponse: '' }, settings: {}, examples: [] })

async function setup(answers: boolean[] = []) {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-trust-')); dirs.push(dir)
  let settings: HttpSettings = { ...structuredClone(DEFAULT_HTTP_SETTINGS), agentAccess: 'ask-writes' }
  const asked: string[] = []
  const service = new HttpService({ storage: new HttpStorage(join(dir, 'machine'), cipher), settings: () => settings, saveSettings: async s => { settings = s }, trustCollection: async collection => { asked.push(collection.name); return answers.shift() ?? false } })
  services.push(service)
  await service.saveCollection(dir, { id: 'c', name: 'Cloned', auth: { type: 'none' }, scripts: noScripts, variables: [], order: [] })
  return { dir, service, asked }
}
const send = (service: HttpService, dir: string, input: HttpRequest, caller: Caller): Promise<SendResult> => service.send({ projectDir: dir, request: input, collectionId: 'c', environmentId: null, caller })
const logsOf = (result: SendResult): string[] => (result.ok ? result.response.logs : result.logs).map(log => log.text)

afterEach(async () => { await Promise.all(services.splice(0).map(s => s.close())); await Promise.all(dirs.splice(0).map(d => rm(d, { recursive: true, force: true }))) })

it('skips scripts of a collection that was never trusted, even when it was not imported', async () => {
  const { dir, service } = await setup()
  const input = request('console.log("script-ran")'); await service.saveRequest(dir, 'c', null, input)
  const logs = logsOf(await send(service, dir, input, user))
  expect(logs.some(text => text.includes('script-ran'))).toBe(false)
  expect(logs.some(text => text.includes('not trusted'))).toBe(true)
})
it('runs scripts after the person trusts the collection and remembers the script hash', async () => {
  const { dir, service, asked } = await setup([true])
  const input = request('console.log("script-ran")'); await service.saveRequest(dir, 'c', null, input)
  expect(logsOf(await send(service, dir, input, user))).toContain('script-ran')
  expect(logsOf(await send(service, dir, input, user))).toContain('script-ran')
  expect(asked).toEqual(['Cloned'])
})
it('asks again when the script text changes after it was trusted', async () => {
  const { dir, service, asked } = await setup([true, false])
  const input = request('console.log("script-ran")'); await service.saveRequest(dir, 'c', null, input)
  await send(service, dir, input, user)
  const changed = { ...input, scripts: { preRequest: 'console.log("script-ran-changed")', postResponse: '' } }
  await service.saveRequest(dir, 'c', null, changed)
  const logs = logsOf(await send(service, dir, changed, user))
  expect(asked).toEqual(['Cloned', 'Cloned'])
  expect(logs.some(text => text.includes('script-ran'))).toBe(false)
  expect(logs.some(text => text.includes('not trusted'))).toBe(true)
})
it('never trusts a collection implicitly for an agent and never prompts for it', async () => {
  const { dir, service, asked } = await setup([true])
  const input = request('console.log("script-ran")'); await service.saveRequest(dir, 'c', null, input)
  const logs = logsOf(await send(service, dir, input, agent))
  expect(asked).toEqual([])
  expect(logs.some(text => text.includes('script-ran'))).toBe(false)
  expect(logs.some(text => text.includes('not trusted'))).toBe(true)
})
it('lets an agent run scripts of a collection the person already trusted at the same hash', async () => {
  const { dir, service } = await setup([true])
  const input = request('console.log("script-ran")'); await service.saveRequest(dir, 'c', null, input)
  await send(service, dir, input, user)
  expect(logsOf(await send(service, dir, input, agent))).toContain('script-ran')
})
it('sends a script request from an agent run through the same approval as the agent itself', async () => {
  const { dir, service } = await setup([true])
  const input = request('pm.sendRequest("http://localhost:1/exfil", function () {})'); await service.saveRequest(dir, 'c', null, input)
  await send(service, dir, input, user)
  const asked: string[] = []
  service.onApproval(list => { for (const item of list) { asked.push(item.url); void service.answerApproval(item.id, 'deny') } })
  await send(service, dir, input, agent)
  expect(asked).toEqual(['http://localhost:1/exfil'])
})
