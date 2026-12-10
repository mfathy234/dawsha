import { afterEach, expect, it } from 'vitest'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { parseData } from '../../src/shared/http/data'
import { matchExample, MockServers } from '../../src/main/http/mocks'
import { HttpRunner } from '../../src/main/http/runner'
import type { Collection, HttpRequest, RunProgress, SendRequest, SendResult } from '../../src/shared/http/types'

const roots: string[] = []
const request: HttpRequest = { id: 'r', name: 'One', kind: 'http', method: 'GET', url: 'http://example.test/users/:id', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [{ id: 'e', name: 'One user', status: 201, headers: [], body: '{"ok":true}', match: { query: { key: 'kind', value: 'one', enabled: true } } }] }
const collection: Collection = { id: 'c', name: 'Demo', dir: '', auth: { type: 'none' }, scripts: request.scripts, variables: [], order: ['r'], folders: {}, requests: { r: request } }
afterEach(async () => { await Promise.all(roots.splice(0).map(d => rm(d, { recursive: true, force: true }))) })
it('parses quoted CSV and JSON data without corrupting commas/newlines', () => {
  expect(parseData('name,note\r\nAlice,"hello,\nworld"\r\nBob,"a""b"', 'csv')).toEqual([{ name: 'Alice', note: 'hello,\nworld' }, { name: 'Bob', note: 'a"b' }])
  expect(parseData('[{"id":42}]', 'json')).toEqual([{ id: '42' }])
  expect(() => parseData('{"id":1}', 'json')).toThrow()
})
it('matches method, colon path segments and example rules', () => {
  expect(matchExample(collection, 'GET', new URL('http://localhost/users/42?kind=one'), {}, '')?.example.name).toBe('One user')
  expect(matchExample(collection, 'POST', new URL('http://localhost/users/42?kind=one'), {}, '')).toBeNull()
  expect(matchExample(collection, 'GET', new URL('http://localhost/users/42?kind=two'), {}, '')).toBeNull()
})
it('serves examples on loopback and emits hit/404 hints', async () => {
  const hits: number[] = []
  const mocks = new MockServers(async () => collection, (_id, hit) => hits.push(hit.status))
  const started = await mocks.start({ id: 'm', name: 'Mock', collectionId: 'c', port: 0, delayMs: 0, running: false }, null)
  try {
    const response = await fetch(`http://127.0.0.1:${started.port}/users/5?kind=one`)
    expect(response.status).toBe(201); expect(await response.json()).toEqual({ ok: true })
    const missing = await fetch(`http://127.0.0.1:${started.port}/missing`)
    expect(missing.status).toBe(404); expect(await missing.text()).toContain('GET /users/:id')
    expect(hits).toEqual([201, 404])
  } finally { await mocks.close() }
})
it('runs data rows with progress and stops on failure', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-runner-')); roots.push(dir)
  const file = join(dir, 'rows.csv'); await writeFile(file, 'id\n1\n2\n3')
  const sent: SendRequest[] = []; const updates: RunProgress[] = []
  const runner = new HttpRunner(async () => collection, async input => {
    sent.push(input)
    return { ok: false, code: 'other', message: 'failed', logs: [] } as SendResult
  }, update => updates.push(structuredClone(update)))
  const done = new Promise<void>(resolve => runner.onDone = resolve)
  runner.start({ projectDir: null, collectionId: 'c', folderId: null, requestIds: ['r'], environmentId: null, iterations: 3, delayMs: 0, dataFile: file, stopOnFailure: true, keepVariables: false })
  await done
  expect(sent).toHaveLength(1); expect(sent[0].variables).toEqual({ id: '1' })
  expect(updates.at(-1)).toMatchObject({ done: true, total: 3, steps: [{ error: 'failed' }] })
})
it('reads the collection on every request so edited examples take effect on a running mock', async () => {
  let current = collection
  let broken = false
  const mocks = new MockServers(async () => { if (broken) throw new Error('gone'); return current }, () => undefined)
  const started = await mocks.start({ id: 'm2', name: 'Mock', collectionId: 'c', port: 0, delayMs: 0, running: false }, null)
  try {
    const url = `http://127.0.0.1:${started.port}/users/5?kind=one`
    expect((await fetch(url)).status).toBe(201)
    const edited = { ...request, examples: [{ ...request.examples[0], status: 202, body: 'edited' }] }
    current = { ...collection, requests: { r: edited } }
    const after = await fetch(url)
    expect(after.status).toBe(202); expect(await after.text()).toBe('edited')
    broken = true
    expect((await fetch(url)).status).toBe(202)
  } finally { await mocks.close() }
})
