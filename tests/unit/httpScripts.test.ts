import { describe, expect, it } from 'vitest'
import { runScript } from '../../src/main/http/scripts'
import type { HttpRequest, HttpResponse } from '../../src/shared/http/types'

const request: HttpRequest = { id: 'r', name: 'Request', kind: 'http', method: 'GET', url: 'http://localhost', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] }
const input = { request, phase: 'pre' as const, variables: {}, environment: {}, collection: {}, globals: {} }
describe('HTTP script sandbox', () => {
  it('captures tests and logs, changes variables and request headers', async () => {
    const result = await runScript(`pm.environment.set('token', 'secret'); pm.variables.set('x', 'local'); pm.request.headers.add({key:'X-Test',value:'yes'}); pm.test('works', () => { pm.expect(pm.environment.get('token')).to.equal('secret'); pm.expect([1,2]).to.have.lengthOf(2); }); console.log('hello', {x:1}); pm.test('failure', () => pm.expect(1).to.equal(2));`, input, async () => { throw new Error('unexpected') })
    expect(result.environment.token).toBe('secret')
    expect(result.variables.x).toBe('local')
    expect(result.request.headers).toContainEqual({ key: 'X-Test', value: 'yes', enabled: true })
    expect(result.tests.map(t => t.passed)).toEqual([true, false])
    expect(result.logs[0].text).toContain('hello')
  })
  it('mediates sendRequest through the parent engine and supports callback assertions', async () => {
    const response = { status: 200, statusText: 'OK', headers: [], bodyText: '{"x":1}', timing: { totalMs: 2 } } as unknown as HttpResponse
    const result = await runScript(`pm.sendRequest('http://localhost/check', (err, response) => { pm.test('nested response', () => { pm.expect(err).to.equal(null); pm.expect(response.json().x).to.equal(1); }); pm.globals.set('nested', response.code); });`, input, async value => { expect(value.url).toBe('http://localhost/check'); return { ok: true, response } })
    expect(result.tests).toEqual([{ name: 'nested response', passed: true }])
    expect(result.globals.nested).toBe('200')
  })
  it('does not expose Node or host functions through constructors', async () => {
    const result = await runScript(`pm.test('no require', () => pm.expect(typeof require).to.equal('undefined')); pm.test('no process', () => pm.expect(typeof process).to.equal('undefined')); pm.test('no constructor escape', () => pm.expect(() => console.log.constructor('return process')()).to.throw()); pm.test('no global escape', () => pm.expect(() => this.constructor.constructor('return process')()).to.throw());`, input, async () => { throw new Error('unexpected') })
    expect(result.tests).toHaveLength(4)
    expect(result.tests.every(test => test.passed)).toBe(true)
  })
  it('prevents scripts from using request file bodies to read arbitrary filesystem paths', async () => {
    let calls = 0
    const result = await runScript(`pm.sendRequest({url:'http://localhost',method:'POST',body:{type:'binary',file:'/private/secret'}}, error => pm.test('blocked', () => pm.expect(error.message).to.include('file')));`, input, async () => { calls++; throw new Error('unexpected') })
    expect(calls).toBe(0)
    expect(result.tests).toEqual([{ name: 'blocked', passed: true }])
    await expect(runScript(`pm.request.body = {type:'binary',file:'/private/secret'};`, input, async () => { throw new Error('unexpected') })).rejects.toThrow(/file/i)
  })
  it('cancels active workers and does not execute queued callbacks after abort', async () => {
    const controller = new AbortController()
    let calls = 0
    const pending = runScript(`pm.sendRequest('http://localhost/first'); pm.sendRequest('http://localhost/second');`, input, async () => { calls++; controller.abort(); return { ok: false, code: 'cancelled', message: 'cancelled', logs: [] } }, controller.signal)
    await expect(pending).rejects.toMatchObject({ name: 'AbortError' })
    expect(calls).toBe(1)
    const alreadyCancelled = new AbortController()
    alreadyCancelled.abort()
    await expect(runScript('while(true) {}', input, async () => { throw new Error('unexpected') }, alreadyCancelled.signal)).rejects.toMatchObject({ name: 'AbortError' })
  })
  it('enforces request limits outside the untrusted VM', async () => {
    let calls = 0
    const controller = new AbortController()
    const timer = setTimeout(() => controller.abort(), 1000)
    try {
      await expect(runScript(`let once = false; __drain = () => ({queue: once ? [] : (once=true,Array.from({length:101},(_,id)=>({id,value:'http://localhost'}))), pending:1});`, input, async () => { calls++; return { ok: false, code: 'other', message: 'test', logs: [] } }, controller.signal)).rejects.toThrow(/request limit/i)
      expect(calls).toBeLessThanOrEqual(100)
    } finally { clearTimeout(timer) }
  })
  it('terminates endless scripts within the five second execution budget', async () => {
    await expect(runScript('while(true) {}', input, async () => { throw new Error('unexpected') })).rejects.toThrow(/timed out|timeout/i)
  }, 8000)
})
