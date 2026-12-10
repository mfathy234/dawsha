import { describe, expect, it } from 'vitest'
import { parseHttpArgs } from '../../src/shared/http/agentArgs'
import { HttpAgentBridge } from '../../src/main/http/agentBridge'
import { PaneRegistry } from '../../src/main/paneRegistry'
import { DEFAULT_HTTP_SETTINGS, type HttpRequest, type SendRequest, type Workspace } from '../../src/shared/http/types'
import type { HttpApi } from '../../src/shared/http/api'

const request: HttpRequest = { id: 'request', name: 'Read', kind: 'http', method: 'GET', url: 'https://example.test', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] }
const workspace: Workspace = { projectDir: '/project', activeEnvironmentId: 'env', globals: [], environments: [{ id: 'env', name: 'Development', variables: [{ key: 'secret', type: 'secret', sharedValue: '', currentValue: 'private', enabled: true }] }], collections: [{ id: 'collection', name: 'API', dir: 'api', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, variables: [], folders: { folder: { id: 'folder', name: 'Users', auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, order: ['request'] } }, requests: { request }, order: ['folder'] }] }
function setup(access = DEFAULT_HTTP_SETTINGS.agentAccess) {
  const panes = new PaneRegistry()
  const identity = panes.register({ paneId: 'pane', ptyId: 'pty', agent: 'codex', cwd: '/project' })
  const sent: SendRequest[] = []
  const api = { load: async () => workspace, send: async (input: SendRequest) => { sent.push(input); return { ok: false, code: 'other', message: 'private', logs: [] } }, history: async () => [], mocks: async () => [] } as unknown as HttpApi
  const bridge = new HttpAgentBridge({ api, panes, settings: () => ({ ...DEFAULT_HTTP_SETTINGS, agentAccess: access }), mask: text => text.replaceAll('private', '***') })
  const run = async (args: string[], token = identity.token) => JSON.parse((await bridge.handle({ args: ['http', ...args], cwd: '/untrusted', pane: { id: 'pane', token } })).out)
  return { run, sent, bridge }
}

describe('HTTP agent commands', () => {
  it('parses repeated variable overrides and runner flags', () => {
    expect(parseHttpArgs(['run', 'API/Users/Read', '--env', 'Development', '--var', 'a=b=c', '--var=x=y'])).toMatchObject({ ok: true, action: { kind: 'run', target: 'API/Users/Read', environment: 'Development', variables: { a: 'b=c', x: 'y' } } })
    expect(parseHttpArgs(['runner', 'API', '--iterations', '0']).ok).toBe(false)
    expect(parseHttpArgs(['envs', '--reveal']).ok).toBe(false)
  })
  it('refuses invalid credentials and disabled HTTP access', async () => {
    expect(await setup().run(['list'], 'wrong')).toMatchObject({ ok: false, error: { code: 'unauthorized' } })
    expect(await setup('off').run(['list'])).toMatchObject({ ok: false, error: { code: 'http_access_off' } })
  })
  it('lists saved paths and strips every environment value', async () => {
    const { run } = setup()
    const list = await run(['list'])
    expect(list).toMatchObject({ ok: true })
    expect(list.result).toEqual(expect.arrayContaining([{ kind: 'collection', collectionId: 'collection', path: 'API' }, { kind: 'folder', collectionId: 'collection', folderId: 'folder', path: 'API/Users' }, expect.objectContaining({ path: 'API/Users/Read', method: 'GET' })]))
    const envs = await run(['envs'])
    expect(envs.result[0]).toMatchObject({ name: 'Development', variables: [{ key: 'secret', type: 'secret' }] })
    expect(JSON.stringify(envs)).not.toContain('private')
    expect(JSON.stringify(envs)).not.toContain('currentValue')
  })
  it('uses verified caller cwd and identity for saved requests', async () => {
    const { run, sent } = setup()
    expect(await run(['run', 'API/Users/Read', '--var', 'id=7'])).toMatchObject({ ok: false, error: { code: 'other', message: '***' } })
    expect(sent[0]).toMatchObject({ projectDir: '/project', collectionId: 'collection', environmentId: 'env', caller: { kind: 'agent', paneId: 'pane', agent: 'codex' }, variables: { id: '7' } })
  })
  it('refuses unknown environments rather than changing active environment', async () => {
    const { run, sent } = setup()
    expect(await run(['run', 'API/Users/Read', '--env', 'Production'])).toMatchObject({ ok: false, error: { code: 'bad_request' } })
    expect(sent).toEqual([])
  })
  it('constructs raw sends with headers and body', async () => {
    const { run, sent } = setup()
    await run(['send', 'POST', 'https://example.test', '--header', 'Content-Type: application/json', '--data', '{"ok":true}'])
    expect(sent[0].request).toMatchObject({ method: 'POST', url: 'https://example.test', headers: [{ key: 'Content-Type', value: 'application/json' }], body: { type: 'raw', text: '{"ok":true}' } })
  })
  it('rates limits sends per pane', async () => {
    const { run } = setup()
    for (let i = 0; i < 30; i += 1) await run(['run', 'API/Users/Read'])
    expect(await run(['run', 'API/Users/Read'])).toMatchObject({ ok: false, error: { code: 'rate_limited' } })
  })
  it('caps response bodies by UTF-8 byte length and keeps body files private', async () => {
    const panes = new PaneRegistry()
    const identity = panes.register({ paneId: 'pane', ptyId: 'pty', agent: 'codex', cwd: '/project' })
    const api = { load: async () => workspace, send: async () => ({ ok: true, response: { bodyText: 'é'.repeat(20_000), bodyFile: '/secret/body', sent: { bodyPreview: 'é'.repeat(20_000) } } }) } as unknown as HttpApi
    const bridge = new HttpAgentBridge({ api, panes, settings: () => DEFAULT_HTTP_SETTINGS })
    const reply = JSON.parse((await bridge.handle({ args: ['http', 'run', 'API/Users/Read'], cwd: '/', pane: { id: 'pane', token: identity.token } })).out)
    expect(Buffer.byteLength(reply.result.bodyText)).toBeLessThanOrEqual(20 * 1024)
    expect(Buffer.byteLength(reply.result.sent.bodyPreview)).toBeLessThanOrEqual(20 * 1024)
    expect(reply.result.bodyFile).toBeNull()
  })
  it('masks secrets containing JSON escape characters before serializing replies', async () => {
    const panes = new PaneRegistry()
    const identity = panes.register({ paneId: 'pane', ptyId: 'pty', agent: 'codex', cwd: '/project' })
    const secret = 'private"\\token'
    const api = { load: async () => workspace, send: async () => ({ ok: false, code: 'other', message: `failed ${secret}`, logs: [] }) } as unknown as HttpApi
    const bridge = new HttpAgentBridge({ api, panes, settings: () => DEFAULT_HTTP_SETTINGS, mask: text => text.replaceAll(secret, '***') })
    const reply = JSON.parse((await bridge.handle({ args: ['http', 'run', 'API/Users/Read'], cwd: '/', pane: { id: 'pane', token: identity.token } })).out)
    expect(reply.error.message).toBe('failed ***')
  })
})
