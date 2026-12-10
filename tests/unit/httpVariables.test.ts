import { describe, expect, it } from 'vitest'
import { maskSecrets, resolveRequest } from '../../src/shared/http/variables'
import type { HttpRequest, Workspace } from '../../src/shared/http/types'

export const request = (patch: Partial<HttpRequest> = {}): HttpRequest => ({ id: 'r', name: 'Request', kind: 'http', method: 'GET', url: 'http://localhost', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [], ...patch })
const workspace: Workspace = { projectDir: null, collections: [{ id: 'c', name: 'C', dir: '', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [{ key: 'v', value: 'collection', enabled: true }], order: [], folders: {}, requests: {} }], environments: [{ id: 'e', name: 'E', variables: [{ key: 'v', type: 'default', currentValue: 'env', sharedValue: '', enabled: true }, { key: 'token', type: 'secret', currentValue: 'hidden-token', sharedValue: '', enabled: true }] }], globals: [{ key: 'v', type: 'default', currentValue: 'global', sharedValue: '', enabled: true }], activeEnvironmentId: 'e' }

describe('HTTP variables', () => {
  it('resolves precedence, nested values, path variables and enabled params', () => {
    const input = request({ url: 'http://localhost/:id/{{v}}', pathVariables: [{ key: 'id', value: '{{token}}', enabled: true }] })
    const result = resolveRequest(input, workspace, 'c', 'e', { data: { v: 'data' }, local: { v: 'local' } })
    expect(result.request.url).toBe('http://localhost/hidden-token/local')
    expect(result.secrets).toContain('hidden-token')
    expect(input.url).toBe('http://localhost/:id/{{v}}')
  })
  it('uses the environment over collection and globals, and preserves unknown placeholders', () => {
    expect(resolveRequest(request({ url: 'http://localhost/{{v}}/{{missing}}' }), workspace, 'c', 'e').request.url).toBe('http://localhost/env/{{missing}}')
  })
  it('resolves dynamic variables and deeply masks strings including URL encodings', () => {
    const result = resolveRequest(request({ url: 'http://localhost/{{$guid}}/{{$timestamp}}/{{$randomInt}}/{{$isoTimestamp}}' }), workspace, null, null)
    expect(result.request.url).not.toContain('{{$')
    expect(maskSecrets({ text: 'secret value secret%20value', nested: ['secret value'] }, ['secret value'])).toEqual({ text: '•••• ••••', nested: ['••••'] })
  })
  it('includes URL credentials and literal authorization header credentials when masking', () => {
    const result = resolveRequest(request({ url: 'http://user:private%20password@localhost', headers: [{ key: 'Authorization', value: 'Bearer literal-token', enabled: true }] }), workspace, null, null)
    expect(maskSecrets(result.request, result.secrets).url).not.toContain('private%20password')
    expect(maskSecrets(result.request, result.secrets).headers[0].value).not.toContain('literal-token')
  })
  it('masks form, JSON and case-varied percent encodings without changing the source', () => {
    const secret = 'private token/"value"'
    const source = { form: new URLSearchParams({ token: secret }).toString(), json: JSON.stringify({ token: secret }), lower: encodeURIComponent(secret).replace(/%[0-9A-F]{2}/g, item => item.toLowerCase()) }
    const masked = maskSecrets(source, [secret])
    expect(masked.form).toBe('token=••••')
    expect(masked.json).toBe('{"token":"••••"}')
    expect(masked.lower).toBe('••••')
    expect(source.form).not.toBe(masked.form)
  })
})

describe('HTTP variable lookup', () => {
  it('does not resolve prototype members as variables', () => {
    const input = request({ url: 'http://localhost/{{constructor}}/{{__proto__}}/{{toString}}/{{hasOwnProperty}}' })
    const result = resolveRequest(input, workspace, 'c', 'e', {})
    expect(result.request.url).toBe('http://localhost/{{constructor}}/{{__proto__}}/{{toString}}/{{hasOwnProperty}}')
  })
  it('still resolves variables literally named like prototype members when defined', () => {
    const result = resolveRequest(request({ url: 'http://localhost/{{constructor}}' }), workspace, 'c', 'e', { constructor: 'ok' })
    expect(result.request.url).toBe('http://localhost/ok')
  })
})
