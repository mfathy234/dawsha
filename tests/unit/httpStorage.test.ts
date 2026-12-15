import { afterEach, describe, expect, it } from 'vitest'
import { mkdir, mkdtemp, readFile, readdir, rm, symlink, utimes, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { HttpStorage, INLINE_BODY_LIMIT } from '../../src/main/http/storage'
import type { Collection, Workspace } from '../../src/shared/http/types'

const dirs: string[] = []
const cipher = { encryptString: (text: string) => Buffer.from(Buffer.from(text).map(n => n ^ 42)), decryptString: (data: Buffer) => Buffer.from(data.map(n => n ^ 42)).toString() }
async function setup() {
  const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-storage-')); dirs.push(dir)
  return { dir, store: new HttpStorage(join(dir, 'machine'), cipher) }
}
function collection(): Collection {
  return { id: 'c', name: '../Demo', dir: '', auth: { type: 'bearer', token: 'top-secret-token' }, scripts: { preRequest: '', postResponse: '' }, variables: [], folders: {}, requests: {}, order: [] }
}
async function files(dir: string): Promise<string[]> {
  const entries = await readdir(dir, { withFileTypes: true })
  return (await Promise.all(entries.map(e => e.isDirectory() ? files(join(dir, e.name)) : readFile(join(dir, e.name), 'utf8').then(text => [text])))).flat()
}
afterEach(async () => { await Promise.all(dirs.splice(0).map(d => rm(d, { recursive: true, force: true }))) })
describe('HTTP storage', () => {
  it('opens a project reached through a linked folder, as /var and /private/var on macOS, but refuses a link inside .dawsha/http', async () => {
    const { dir, store } = await setup()
    const real = join(dir, 'real-project'); await mkdir(real)
    const linked = join(dir, 'linked-project'); await symlink(real, linked, 'junction')
    const workspace = await store.load(linked)
    workspace.collections.push(collection())
    await store.save(workspace)
    expect((await store.load(linked)).collections).toHaveLength(1)
    const outside = join(dir, 'outside'); await mkdir(outside)
    await symlink(outside, join(real, '.dawsha', 'http', 'sneaky'), 'junction')
    await expect(store.load(linked)).rejects.toThrow('symbolic links')
  })
  it('keeps secrets and current values out of every project file and reloads encrypted values', async () => {
    const { dir, store } = await setup()
    const workspace = await store.load(dir)
    workspace.collections.push(collection())
    workspace.environments.push({ id: 'env', name: 'Local', variables: [
      { key: 'password', type: 'secret', sharedValue: 'secret-shared', currentValue: 'secret-current', enabled: true },
      { key: 'host', type: 'default', sharedValue: 'shared-host', currentValue: 'private-host', enabled: true }
    ] })
    await store.save(workspace)
    const written = (await files(join(dir, '.dawsha', 'http'))).join('\n')
    for (const secret of ['secret-shared', 'secret-current', 'top-secret-token', 'private-host']) expect(written).not.toContain(secret)
    const loaded = await new HttpStorage(join(dir, 'machine'), cipher).load(dir)
    expect(loaded.environments[0].variables[0].currentValue).toBe('secret-current')
    expect(loaded.environments[0].variables[1].currentValue).toBe('private-host')
    expect(loaded.collections[0].auth).toEqual({ type: 'bearer', token: expect.stringMatching(/^\{\{.+\}\}$/) })
  })
  it('writes nested request files and preserves unrelated files on renames', async () => {
    const { dir, store } = await setup()
    const workspace = await store.load(dir)
    const c = collection(); c.auth = { type: 'none' }
    c.folders.f = { id: 'f', name: 'Folder', auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: ['r'] }; c.order = ['f']
    c.requests.r = { id: 'r', name: 'Request', kind: 'http', method: 'GET', url: 'http://localhost', params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [] }
    c.folders.empty = { id: 'empty', name: 'Empty', auth: { type: 'inherit' }, scripts: { preRequest: '', postResponse: '' }, order: [] }; c.order.push('empty')
    workspace.collections.push(c); await store.save(workspace)
    const loaded = await store.load(dir); expect(loaded.collections[0].requests.r.name).toBe('Request')
    expect((await readdir(loaded.collections[0].dir)).some(name => name.startsWith('empty-'))).toBe(true)
    await writeFile(join(loaded.collections[0].dir, 'notes.txt'), 'keep me')
    loaded.collections[0].requests.r.name = 'Renamed'; await store.save(loaded)
    expect(await readFile(join(loaded.collections[0].dir, 'notes.txt'), 'utf8')).toBe('keep me')
    expect((await files(loaded.collections[0].dir)).filter(x => x.includes('"id": "r"'))).toHaveLength(1)
  })
  it('emits external workspace changes', async () => {
    const { dir, store } = await setup(); await store.load(dir)
    const event = new Promise<Workspace['projectDir']>(resolve => store.watch(dir, resolve))
    await writeFile(join(dir, '.dawsha', 'http', 'globals.json'), '[]')
    expect(await event).toBe(dir); store.close()
  })
  it('extracts secrets from directly saved JSON, query and form bodies', async () => {
    const { dir, store } = await setup(); const workspace = await store.load(dir)
    const c = collection(); c.auth = { type: 'none' }
    c.requests.r = { id: 'r', name: 'Request', kind: 'http', method: 'POST', url: 'http://localhost?apiKey=query-private', params: [], pathVariables: [], headers: [], body: { type: 'raw', language: 'json', text: '{"password":"raw-private"}' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [{ id: 'ex', name: 'Example', status: 200, headers: [], body: '{"token":"example-private"}' }] }; c.order = ['r']; workspace.collections.push(c)
    await store.save(workspace)
    const written = (await files(join(dir, '.dawsha', 'http'))).join('\n')
    expect(written).not.toContain('query-private'); expect(written).not.toContain('raw-private')
    expect(written).not.toContain('example-private')
  })
  it('does not substitute inside variable references when a credential is a short word', async () => {
    const { dir, store } = await setup(); const workspace = await store.load(dir)
    const c = collection(); c.auth = { type: 'bearer', token: 'secret' }; workspace.collections.push(c)
    await store.save(workspace)
    const loaded = await store.load(dir)
    expect(loaded.collections[0].auth).toEqual({ type: 'bearer', token: expect.stringMatching(/^\{\{[^{}]+\}\}$/) })
  })
  it('preserves structural identifiers when a secret equals a collection id', async () => {
    const { dir, store } = await setup(); const workspace = await store.load(dir)
    const c = collection(); c.auth = { type: 'none' }; workspace.collections.push(c)
    workspace.globals.push({ key: 'token', type: 'secret', sharedValue: '', currentValue: 'c', enabled: true })
    await store.save(workspace)
    expect((await store.load(dir)).collections[0].id).toBe('c')
  })
  it('evicts the oldest stored responses once the total passes the ceiling and drops unlisted ones', async () => {
    const { dir, store } = await setup()
    const folder = join(dir, 'machine', 'http', store.key(null), 'responses')
    await store.saveResponse(null, 'old', { body: 'x'.repeat(100) } as never)
    await store.saveResponse(null, 'mid', { body: 'y'.repeat(100) } as never)
    await store.saveResponse(null, 'new', { body: 'z'.repeat(100) } as never)
    await store.saveResponse(null, 'gone', { body: 'w' } as never)
    const now = Date.now() / 1000
    await Promise.all([['old', 300], ['mid', 200], ['new', 100], ['gone', 50]].map(([id, age]) => utimes(join(folder, `${id}.json`), now - Number(age), now - Number(age))))
    const size = (await readFile(join(folder, 'new.json'))).length
    await store.pruneResponses(null, new Set(['old', 'mid', 'new']), size * 3)
    expect((await readdir(folder)).sort()).toEqual(['mid.json', 'new.json', 'old.json'])
    await store.pruneResponses(null, new Set(['old', 'mid', 'new']), size * 4)
    expect((await readdir(folder)).sort()).toEqual(['mid.json', 'new.json', 'old.json'])
    await store.pruneResponses(null, new Set(['old', 'mid', 'new']), size * 2 + 10)
    expect((await readdir(folder)).sort()).toEqual(['mid.json', 'new.json'])
    await store.pruneResponses(null, new Set(['old', 'mid', 'new']), 0)
    expect(await readdir(folder)).toEqual([])
  })
  it('keeps a body over the inline limit in a file of its own and reads it back', async () => {
    const { dir, store } = await setup()
    const folder = join(dir, 'machine', 'http', store.key(null), 'responses')
    const big = 'x'.repeat(INLINE_BODY_LIMIT + 10)
    await store.saveResponse(null, 'big', { status: 200, bodyText: big } as never)
    await store.saveResponse(null, 'small', { status: 200, bodyText: 'tiny' } as never)
    expect((await readdir(folder)).sort()).toEqual(['big.body', 'big.json', 'small.json'])
    expect((await readFile(join(folder, 'big.json'), 'utf8'))).not.toContain('xxxxxxxx')
    expect((await store.readResponse(null, 'big'))?.bodyText).toBe(big)
    expect((await store.readResponse(null, 'small'))?.bodyText).toBe('tiny')
    await store.pruneResponses(null, new Set(['small']))
    expect(await readdir(folder)).toEqual(['small.json'])
    await store.saveResponse(null, 'big', { status: 200, bodyText: 'now small' } as never)
    expect((await readdir(folder)).sort()).toEqual(['big.json', 'small.json'])
  })
})
