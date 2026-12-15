import { afterEach, describe, expect, it } from 'vitest'
import { createLspHost, type LspHost } from '../../src/main/lsp/host'
import type { HostCall } from '../../src/main/lsp/hostClient'
import type { HostMessage, HostReply, HostRequest, ServerSpec } from '../../src/main/lsp/protocol'
import { fakeLauncher, type FakeOptions } from './support/fakeLanguageServer'

let counter = 0
const spec = (id = 'ts:/work/app', language: ServerSpec['language'] = 'typescript'): ServerSpec => ({ id, language, label: 'fake', command: 'fake', args: [], cwd: '/work/app', rootPath: '/work/app' })
const uri = 'file:///work/app/src/a.ts'
const next = (): number => ++counter

const hosts: LspHost[] = []
function setup(options: FakeOptions = {}, extra: { idleMs?: number; maxPerLanguage?: number; requestMs?: number } = {}) {
  const events: HostMessage[] = []
  const fake = fakeLauncher(options)
  const host = createLspHost({ launch: fake.launch, emit: (message) => events.push(message), stopMs: 50, ...extra })
  hosts.push(host)
  const send = (request: HostCall): Promise<HostReply> => host.handle({ ...request, id: next() } as HostRequest)
  return { host, fake, events, send }
}
const states = (events: HostMessage[], key = 'ts:/work/app'): string[] => events.flatMap((event) => 'event' in event && event.event === 'state' && event.key === key ? [event.state] : [])
const until = async (check: () => boolean, ms = 3000): Promise<void> => {
  const end = Date.now() + ms
  while (!check()) {
    if (Date.now() > end) throw new Error('timed out waiting')
    await new Promise((resolve) => setTimeout(resolve, 5))
  }
}
const open = (send: ReturnType<typeof setup>['send'], text = 'const a = 1\n') => send({ op: 'open', spec: spec(), uri, languageId: 'typescript', version: 1, text })

afterEach(async () => { await Promise.all(hosts.splice(0).map((host) => host.dispose())) })

describe('language host', () => {
  it('starts nothing until a document opens, then sends the full text once', async () => {
    const { fake, send } = setup()
    expect(fake.servers).toHaveLength(0)
    await open(send, 'const a = 1\n')
    await until(() => fake.servers[0]?.methods('notification').includes('textDocument/didOpen'))
    const server = fake.servers[0]
    expect(server.methods()).toEqual(expect.arrayContaining(['initialize', 'initialized', 'textDocument/didOpen']))
    const didOpen = server.log.find((entry) => entry.method === 'textDocument/didOpen')?.params as { textDocument: { text: string; version: number } }
    expect(didOpen.textDocument).toMatchObject({ text: 'const a = 1\n', version: 1 })
  })

  it('forwards edits as incremental changes and never sends the whole text again', async () => {
    const { fake, send } = setup()
    await open(send, 'const a = 1\nconst b = 2\n')
    await until(() => fake.servers[0]?.methods('notification').includes('textDocument/didOpen'))
    const change = { range: { start: { line: 1, character: 6 }, end: { line: 1, character: 7 } }, text: 'bee' }
    await send({ op: 'change', key: 'ts:/work/app', uri, version: 2, changes: [change] })
    await until(() => fake.servers[0].methods().includes('textDocument/didChange'))
    const sent = fake.servers[0].log.find((entry) => entry.method === 'textDocument/didChange')?.params as { contentChanges: unknown[]; textDocument: { version: number } }
    expect(sent.contentChanges).toEqual([change])
    expect(sent.textDocument.version).toBe(2)
    expect(JSON.stringify(sent)).not.toContain('const a = 1')
  })

  it('sends the whole text to a server that only does full sync, kept in step by the host', async () => {
    const { fake, send } = setup({ sync: 1 })
    await open(send, 'abc\n')
    await until(() => fake.servers[0]?.methods('notification').includes('textDocument/didOpen'))
    await send({ op: 'change', key: 'ts:/work/app', uri, version: 2, changes: [{ range: { start: { line: 0, character: 1 }, end: { line: 0, character: 2 } }, text: 'X' }] })
    await until(() => fake.servers[0].methods().includes('textDocument/didChange'))
    const sent = fake.servers[0].log.find((entry) => entry.method === 'textDocument/didChange')?.params as { contentChanges: Array<{ text: string; range?: unknown }> }
    expect(sent.contentChanges).toEqual([{ text: 'aXc\n' }])
  })

  it('runs requests at the same time and cancels one without touching the other', async () => {
    const release: Array<() => void> = []
    let serverSawCancel = false
    const { fake, send } = setup({
      handlers: {
        'textDocument/hover': (params, token) => new Promise((resolve, reject) => {
          const line = (params as { position: { line: number } }).position.line
          token.onCancellationRequested(() => { serverSawCancel = true; reject(Object.assign(new Error('cancelled'), { code: -32800 })) })
          release[line] = () => resolve({ contents: `hover ${line}` })
        })
      }
    })
    await open(send)
    const a = send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/hover', params: { textDocument: { uri }, position: { line: 0, character: 0 } } })
    const b = send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/hover', params: { textDocument: { uri }, position: { line: 1, character: 0 } } })
    await until(() => release[0] !== undefined && release[1] !== undefined)
    release[1]()
    expect(await b).toMatchObject({ ok: true, result: { contents: 'hover 1' } })
    const pendingId = counter - 1
    await send({ op: 'cancel', target: pendingId })
    expect(await a).toMatchObject({ ok: false, cancelled: true })
    await until(() => serverSawCancel)
    expect(fake.servers[0].killed).toBe(false)
  })

  it('cancels a request that outlives its time limit', async () => {
    const { send } = setup({ handlers: { 'textDocument/hover': (_params, token) => new Promise((_resolve, reject) => { token.onCancellationRequested(() => reject(Object.assign(new Error('x'), { code: -32800 }))) }) } }, { requestMs: 40 })
    await open(send)
    const reply = await send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/hover', params: {} })
    expect(reply).toMatchObject({ ok: false, cancelled: true })
  })

  it('caps a completion list at 200 items', async () => {
    const items = Array.from({ length: 500 }, (_value, index) => ({ label: `item${index}` }))
    const { send } = setup({ handlers: { 'textDocument/completion': () => items } })
    await open(send)
    const reply = await send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/completion', params: {} })
    expect(reply).toMatchObject({ ok: true, truncated: true })
    expect((reply as { result: { items: unknown[]; isIncomplete: boolean } }).result.items).toHaveLength(200)
  })

  it('reports loading while the server shows progress, then ready, and passes diagnostics for open documents only', async () => {
    const { fake, events, send } = setup({
      onStart(server) {
        server.conn.onNotification('initialized', () => {
          void server.conn.sendRequest('window/workDoneProgress/create', { token: 'load' })
          void server.conn.sendNotification('$/progress', { token: 'load', value: { kind: 'begin', title: 'Loading solution' } })
          setTimeout(() => {
            void server.conn.sendNotification('textDocument/publishDiagnostics', { uri, diagnostics: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, message: 'bad', severity: 1 }] })
            void server.conn.sendNotification('textDocument/publishDiagnostics', { uri: 'file:///other.ts', diagnostics: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, message: 'x' }] })
            void server.conn.sendNotification('$/progress', { token: 'load', value: { kind: 'end' } })
          }, 30)
        })
      }
    })
    await open(send)
    await until(() => states(events).length >= 4)
    expect(states(events)).toEqual(['starting', 'ready', 'loading', 'ready'])
    await until(() => events.some((event) => 'event' in event && event.event === 'diagnostics'))
    const diagnostics = events.filter((event) => 'event' in event && event.event === 'diagnostics')
    expect(diagnostics).toHaveLength(1)
    expect(diagnostics[0]).toMatchObject({ uri, diagnostics: [{ message: 'bad' }] })
    void fake
  })

  it('matches diagnostics to a document when the server writes its URI another way', async () => {
    const opened = 'file:///C:/work/app/src/a.ts'
    const { send, events } = setup({
      onStart(server) {
        server.conn.onNotification('textDocument/didOpen', () => {
          void server.conn.sendNotification('textDocument/publishDiagnostics', { uri: 'file:///c%3A/work/app/src/a.ts', diagnostics: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, message: 'bad' }] })
        })
      }
    })
    await send({ op: 'open', spec: spec(), uri: opened, languageId: 'typescript', version: 1, text: 'x' })
    await until(() => events.some((event) => 'event' in event && event.event === 'diagnostics'))
    expect(events.find((event) => 'event' in event && event.event === 'diagnostics')).toMatchObject({ uri: opened })
  })

  it('opens documents again when a server that ignores early opens finishes loading', async () => {
    const { fake, events, send } = setup({
      onStart(server) {
        server.conn.onNotification('initialized', () => {
          void server.conn.sendNotification('$/progress', { token: 't', value: { kind: 'begin', title: 'Loading solution' } })
          setTimeout(() => { void server.conn.sendNotification('$/progress', { token: 't', value: { kind: 'end' } }) }, 40)
        })
      }
    })
    await send({ op: 'open', spec: { ...spec(), reportsLoad: true, reopenAfterLoad: true }, uri, languageId: 'typescript', version: 1, text: 'abc' })
    await until(() => states(events).filter((state) => state === 'ready').length === 1 && states(events).includes('loading'))
    expect([states(events)[0], states(events).at(-1)]).toEqual(['starting', 'ready'])
    const opens = fake.servers[0].methods('notification').filter((method) => method === 'textDocument/didOpen' || method === 'textDocument/didClose')
    expect(opens).toEqual(['textDocument/didOpen', 'textDocument/didClose', 'textDocument/didOpen'])
  })

  it('answers server requests for configuration', async () => {
    let answer: unknown
    const { send } = setup({ onStart(server) { server.conn.onNotification('initialized', () => { void server.conn.sendRequest('workspace/configuration', { items: [{}, {}] }).then((value) => { answer = value }) }) } })
    await open(send)
    await until(() => answer !== undefined)
    expect(answer).toEqual([null, null])
  })

  it('stops an idle server after the idle time and starts it again with the latest text on the next request', async () => {
    const { fake, events, send } = setup({ handlers: { 'textDocument/hover': () => ({ contents: 'ok' }) } }, { idleMs: 60 })
    await open(send, 'abc\n')
    await until(() => states(events).includes('ready'))
    await send({ op: 'change', key: 'ts:/work/app', uri, version: 2, changes: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, text: 'Z' }] })
    await until(() => states(events).includes('idle'))
    await until(() => fake.servers[0].killed)
    expect(fake.servers[0].methods()).toEqual(expect.arrayContaining(['shutdown']))
    expect(fake.servers[0].killed).toBe(true)
    const reply = await send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/hover', params: {} })
    expect(reply).toMatchObject({ ok: true })
    expect(fake.servers).toHaveLength(2)
    const reopened = fake.servers[1].log.find((entry) => entry.method === 'textDocument/didOpen')?.params as { textDocument: { text: string } }
    expect(reopened.textDocument.text).toBe('Zabc\n')
  })

  it('keeps at most two servers per language by stopping the least recently used', async () => {
    const { fake, events, send } = setup({}, { maxPerLanguage: 2 })
    const openAt = async (id: string) => {
      await send({ op: 'open', spec: spec(id), uri: `file:///${id}/a.ts`, languageId: 'typescript', version: 1, text: '' })
      await until(() => states(events, id).includes('ready'))
    }
    await openAt('ts:/one')
    await new Promise((resolve) => setTimeout(resolve, 5))
    await openAt('ts:/two')
    await new Promise((resolve) => setTimeout(resolve, 5))
    await openAt('ts:/three')
    await until(() => states(events, 'ts:/one').includes('stopped'))
    expect(fake.servers[0].killed).toBe(true)
    expect(fake.servers[1].killed).toBe(false)
    expect(fake.servers[2].killed).toBe(false)
  })

  it('does not count servers of another language against the limit', async () => {
    const { fake, events, send } = setup({}, { maxPerLanguage: 1 })
    await send({ op: 'open', spec: spec('ts:/a'), uri: 'file:///a/a.ts', languageId: 'typescript', version: 1, text: '' })
    await send({ op: 'open', spec: spec('cs:/a', 'csharp'), uri: 'file:///a/a.cs', languageId: 'csharp', version: 1, text: '' })
    await until(() => states(events, 'ts:/a').includes('ready') && states(events, 'cs:/a').includes('ready'))
    expect(fake.servers.every((server) => !server.killed)).toBe(true)
  })

  it('opens a document for one request when it is not open, then closes it', async () => {
    const { fake, send } = setup({ handlers: { 'textDocument/definition': () => [] } })
    await open(send)
    const other = 'file:///work/app/src/b.ts'
    const reply = await send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/definition', params: { textDocument: { uri: other } }, temp: { uri: other, languageId: 'typescript', text: 'x' } })
    expect(reply).toMatchObject({ ok: true })
    await until(() => fake.servers[0].methods().includes('textDocument/didClose'))
    const opened = fake.servers[0].log.filter((entry) => entry.method === 'textDocument/didOpen').map((entry) => (entry.params as { textDocument: { uri: string } }).textDocument.uri)
    expect(opened).toEqual([uri, other])
  })

  it('reports a stopped server when the process exits and restarts it for the next request', async () => {
    const { fake, events, send } = setup({ handlers: { 'textDocument/hover': () => ({ contents: 'again' }) } })
    await open(send)
    await until(() => states(events).includes('ready'))
    fake.servers[0].exit(1, 'boom\nlast line')
    await until(() => states(events).includes('stopped'))
    const stopped = events.find((event) => 'event' in event && event.event === 'state' && event.state === 'stopped') as { message?: string }
    expect(stopped.message).toContain('last line')
    expect(await send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/hover', params: {} })).toMatchObject({ ok: true, result: { contents: 'again' } })
  })

  it('gives up after repeated crashes until it is restarted by hand', async () => {
    const { fake, events, send } = setup()
    await open(send)
    for (let round = 0; round < 3; round++) {
      await until(() => fake.servers.length === round + 1 && states(events).filter((state) => state === 'ready').length === round + 1)
      fake.servers[round].exit(1)
      await until(() => states(events).filter((state) => state === 'stopped' || state === 'error').length === round + 1)
      if (round < 2) await open(send)
    }
    expect(states(events).at(-1)).toBe('error')
    const reply = await send({ op: 'request', key: 'ts:/work/app', spec: spec(), method: 'textDocument/hover', params: {} })
    expect(reply).toMatchObject({ ok: false })
    await send({ op: 'restart', key: 'ts:/work/app' })
    await until(() => fake.servers.length === 4)
  })

  it('emits quiet once no document and no server remain', async () => {
    const { events, send } = setup()
    await open(send)
    await until(() => states(events).includes('ready'))
    await send({ op: 'close', key: 'ts:/work/app', uri })
    await send({ op: 'stop', key: 'ts:/work/app' })
    expect(events.some((event) => 'event' in event && event.event === 'quiet')).toBe(true)
  })
})
