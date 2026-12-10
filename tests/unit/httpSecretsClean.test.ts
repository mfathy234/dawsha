import { describe, expect, it } from 'vitest'
import { protectWorkspace, secretName } from '../../src/main/http/secrets'
import { maskSecrets } from '../../src/shared/http/variables'
import type { HttpRequest, Workspace } from '../../src/shared/http/types'

const request = (patch: Partial<HttpRequest>): HttpRequest => ({ id: 'r', name: 'Request', kind: 'http', method: 'GET', url: 'http://localhost', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [], ...patch })
const workspace = (variables: Workspace['globals'], item: HttpRequest): Workspace => ({
  projectDir: null, globals: variables, environments: [], activeEnvironmentId: null,
  collections: [{ id: 'c', name: 'C', dir: '', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], order: [item.id], folders: {}, requests: { [item.id]: item } }]
} as unknown as Workspace)
const secret = (key: string, currentValue: string): Workspace['globals'][number] => ({ key, type: 'secret', sharedValue: '', currentValue, enabled: true })

describe('workspace secret protection', () => {
  it('replaces only whole field values that were moved, never substrings', () => {
    const item = request({ url: 'http://localhost/prefix-hunter22secret-suffix', body: { type: 'raw', language: 'text', text: 'hunter22secret' } })
    const protectedSpace = protectWorkspace(workspace([secret('api_token', 'hunter22secret')], item))
    const saved = protectedSpace.collections[0].requests.r
    expect(saved.url).toBe('http://localhost/prefix-hunter22secret-suffix')
    expect(saved.body).toMatchObject({ text: '{{api_token}}' })
  })
  it('does not treat values shorter than six characters as replaceable secrets', () => {
    const item = request({ body: { type: 'raw', language: 'text', text: 'abc' }, url: 'abc' })
    const saved = protectWorkspace(workspace([secret('api_token', 'abc')], item)).collections[0].requests.r
    expect(saved.url).toBe('abc')
    expect(saved.body).toMatchObject({ text: 'abc' })
  })
  it('does not treat expiry and token type variables as secrets', () => {
    for (const name of ['access_token_expires_at', 'expires', 'tokenType', 'token_type', 'expires_in']) expect(secretName(name)).toBe(false)
    for (const name of ['access_token', 'refresh_token', 'password', 'api_key']) expect(secretName(name)).toBe(true)
    const globals = [{ key: 'token_type', type: 'default' as const, sharedValue: 'Bearer', currentValue: 'Bearer', enabled: true }, { key: 'access_token_expires_at', type: 'default' as const, sharedValue: '1700000000000', currentValue: '1700000000000', enabled: true }]
    const result = protectWorkspace(workspace(globals, request({})))
    expect(result.globals.map(variable => variable.type)).toEqual(['default', 'default'])
    expect(result.globals[1].sharedValue).toBe('1700000000000')
  })
})

describe('response masking', () => {
  it('masks whole tokens only', () => {
    const masked = maskSecrets({ a: 'token=hunter22secret&x=1', b: '"hunter22secret"', c: 'xhunter22secretx', d: 'hunter22secret2' }, ['hunter22secret'])
    expect(masked).toEqual({ a: 'token=••••&x=1', b: '"••••"', c: 'xhunter22secretx', d: 'hunter22secret2' })
  })
  it('skips secrets shorter than six characters', () => {
    expect(maskSecrets('the pass is abc12 ok', ['abc12'])).toBe('the pass is abc12 ok')
  })
  it('still masks encoded variants on token boundaries', () => {
    expect(maskSecrets('q=a%20b%26c-secret', ['a b&c-secret'])).toBe('q=••••')
  })
})
