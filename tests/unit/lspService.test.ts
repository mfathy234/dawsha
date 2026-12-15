import { afterEach, describe, expect, it, vi } from 'vitest'
import type { LspDiagnosticsEvent, LspStateEvent } from '../../src/shared/lsp'
import { createLspService } from '../../src/main/lsp/service'
import type { Detection } from '../../src/main/lsp/servers'
import type { HostEvent, ServerSpec } from '../../src/main/lsp/protocol'
import type { HostCall } from '../../src/main/lsp/hostClient'

const spec: ServerSpec = { id: 'ts:/p', language: 'typescript', label: 'fake-ts', command: 'x', args: [], cwd: '/p', rootPath: '/p' }

function setup(detection: Detection = { ok: true, spec }) {
  const calls: HostCall[] = []
  const posted: HostCall[] = []
  const listeners = new Set<(event: HostEvent) => void>()
  const diagnostics: LspDiagnosticsEvent[] = []
  const states: LspStateEvent[] = []
  let current = detection
  const service = createLspService({
    host: {
      call: async (request) => { calls.push(request); return { id: 1, ok: true, result: null } },
      start: (request) => { calls.push(request); return { id: 77, reply: Promise.resolve({ id: 77, ok: true, result: { answer: 1 } }) } },
      post: (request) => { posted.push(request) },
      onEvent: (listener) => { listeners.add(listener); return () => { listeners.delete(listener) } },
      dispose: () => undefined
    },
    detect: async () => current,
    async resolveFile(_folder, path) { return path.startsWith('..') ? { ok: false, error: 'outside' } : { ok: true, full: `/p/${path}`, rel: path } },
    readText: async () => 'disk text',
    relative: async () => null,
    installCsharp: async () => ({ ok: true }),
    emitDiagnostics: (event) => { diagnostics.push(event) },
    emitState: (event) => { states.push(event) }
  })
  return { service, calls, posted, diagnostics, states, emit: (event: HostEvent) => listeners.forEach((listener) => listener(event)), setDetection: (next: Detection) => { current = next } }
}
const open = { folder: '/p', path: 'src/a.ts', version: 1, text: 'let a' }
afterEach(() => vi.useRealTimers())

describe('language service', () => {
  it('opens a document in the host with its URI and language, and ignores files no server serves', async () => {
    const { service, calls } = setup()
    expect(await service.open({ ...open, path: 'readme.md' })).toBeNull()
    expect(await service.open(open)).toMatchObject({ language: 'typescript', state: 'starting', server: 'fake-ts' })
    expect(calls[0]).toMatchObject({ op: 'open', languageId: 'typescript', version: 1, text: 'let a', uri: expect.stringMatching(/^file:\/\/\/.*src\/a\.ts$/) })
  })

  it('does not open files that are over the size limit or outside the project', async () => {
    const { service, calls } = setup()
    expect(await service.open({ ...open, text: 'x'.repeat(2 * 1024 * 1024 + 1) })).toBeNull()
    expect(await service.open({ ...open, path: '../out.ts' })).toBeNull()
    expect(calls).toHaveLength(0)
  })

  it('forwards edits and closes only for documents that are open', async () => {
    const { service, posted } = setup()
    service.change({ folder: '/p', path: 'src/a.ts', version: 2, changes: [{ text: 'x' }] })
    expect(posted).toHaveLength(0)
    await service.open(open)
    service.change({ folder: '/p', path: 'src/a.ts', version: 2, changes: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, text: 'x' }] })
    service.close({ folder: '/p', path: 'src/a.ts' })
    expect(posted.map((call) => call.op)).toEqual(['change', 'close'])
  })

  it('adds the document URI to a request and refuses methods it does not know', async () => {
    const { service, calls } = setup()
    await service.open(open)
    expect(await service.request({ folder: '/p', path: 'src/a.ts', method: 'workspace/willDeleteFiles', params: {}, requestId: 1 })).toMatchObject({ ok: false })
    expect(await service.request({ folder: '/p', path: 'src/a.ts', method: 'textDocument/hover', params: { position: { line: 0, character: 1 } }, requestId: 2 })).toMatchObject({ ok: true, result: { answer: 1 } })
    const sent = calls.at(-1) as Extract<HostCall, { op: 'request' }>
    expect(sent.params).toMatchObject({ position: { line: 0, character: 1 }, textDocument: { uri: expect.stringContaining('src/a.ts') } })
    expect(sent.temp).toBeUndefined()
  })

  it('opens the file from disk for one request when the editor has not opened it', async () => {
    const { service, calls } = setup()
    await service.request({ folder: '/p', path: 'src/b.ts', method: 'textDocument/hover', params: {}, requestId: 3 })
    expect((calls.at(-1) as Extract<HostCall, { op: 'request' }>).temp).toMatchObject({ text: 'disk text', languageId: 'typescript' })
  })

  it('does not wrap workspace-wide requests in a document', async () => {
    const { service, calls } = setup()
    await service.request({ folder: '/p', path: 'src/a.ts', method: 'workspace/symbol', params: { query: 'Order' }, requestId: 4 })
    const sent = calls.at(-1) as Extract<HostCall, { op: 'request' }>
    expect(sent.params).toEqual({ query: 'Order' })
    expect(sent.temp).toBeUndefined()
  })

  it('cancels the host request behind a request id, and a cancel that arrives first wins', async () => {
    const { service, posted } = setup()
    await service.open(open)
    const running = service.request({ folder: '/p', path: 'src/a.ts', method: 'textDocument/hover', params: {}, requestId: 9 })
    service.cancel(9)
    await running
    service.cancel(10)
    expect(await service.request({ folder: '/p', path: 'src/a.ts', method: 'textDocument/hover', params: {}, requestId: 10 })).toMatchObject({ ok: false, cancelled: true })
    expect(posted.filter((call) => call.op === 'cancel').length).toBeLessThanOrEqual(1)
  })

  it('maps host diagnostics back to the project-relative path and server states to the folder', async () => {
    const { service, emit, diagnostics, states, calls } = setup()
    await service.open(open)
    const uri = (calls[0] as Extract<HostCall, { op: 'open' }>).uri
    emit({ event: 'diagnostics', key: 'ts:/p', uri, diagnostics: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, message: 'bad', severity: 1 }] })
    expect(diagnostics).toEqual([{ folder: '/p', path: 'src/a.ts', diagnostics: [expect.objectContaining({ message: 'bad' })] }])
    emit({ event: 'state', key: 'ts:/p', state: 'loading', message: 'Loading project' })
    expect(states.at(-1)).toMatchObject({ folder: '/p', language: 'typescript', state: 'loading', message: 'Loading project', server: 'fake-ts' })
    expect(service.stateOf('/p', 'typescript')).toMatchObject({ state: 'loading' })
    const sent = diagnostics.length
    emit({ event: 'diagnostics', key: 'ts:/p', uri: 'file:///unknown.ts', diagnostics: [] })
    expect(diagnostics).toHaveLength(sent)
  })

  it('reports a missing server with the install offer, keeps the text, and opens it once the server exists', async () => {
    const { service, calls, states, setDetection } = setup({ ok: false, language: 'csharp', canInstall: true, message: 'No C# language server found.' })
    expect(await service.open({ folder: '/p', path: 'A.cs', version: 1, text: 'class A {}' })).toMatchObject({ state: 'missing', canInstall: true })
    service.change({ folder: '/p', path: 'A.cs', version: 2, changes: [{ range: { start: { line: 0, character: 6 }, end: { line: 0, character: 7 } }, text: 'B' }] })
    expect(states.at(-1)).toMatchObject({ state: 'missing' })
    setDetection({ ok: true, spec: { ...spec, id: 'cs:/p', language: 'csharp', label: 'csharp-ls' } })
    expect(await service.install()).toEqual({ ok: true })
    expect(calls.at(-1)).toMatchObject({ op: 'open', text: 'class B {}', version: 2 })
  })

  it('answers state without starting a server', async () => {
    const { service, calls } = setup()
    expect(await service.state('/p', 'src/a.ts')).toMatchObject({ state: 'idle', server: 'fake-ts' })
    expect(calls).toHaveLength(0)
    expect(await service.state('/p', 'notes.txt')).toBeNull()
  })

  it('restarts a revoked server with the freshly detected spec, and stops it when none is found any more', async () => {
    const { service, calls, setDetection } = setup()
    await service.open(open)
    calls.length = 0
    const fresh: ServerSpec = { ...spec, command: 'bundled-ts', args: ['--stdio'] }
    setDetection({ ok: true, spec: fresh })
    await service.restart('/p', 'src/a.ts')
    expect(calls.find((call) => call.op === 'restart')).toMatchObject({ key: 'ts:/p', spec: fresh })
    calls.length = 0
    setDetection({ ok: false, message: 'gone', canInstall: false } as Detection)
    await service.restart('/p', 'src/a.ts')
    expect(calls.map((call) => call.op)).toContain('stop')
    expect(calls.map((call) => call.op)).not.toContain('restart')
  })

  it('ends language server trees the language process did not report closed when Dawsha quits', async () => {
    const kill = vi.fn(async (_pid: number) => undefined)
    const dispose = vi.fn()
    const service = createLspService({
      host: { call: async () => ({ id: 1, ok: true, result: null }), start: () => ({ id: 1, reply: Promise.resolve({ id: 1, ok: true, result: null }) }), post: () => undefined, onEvent: () => () => undefined, dispose, shutdown: async () => undefined, serverPids: () => [901, 902] },
      detect: async () => ({ ok: true, spec }),
      resolveFile: async (_folder, path) => ({ ok: true, full: `/p/${path}`, rel: path }),
      readText: async () => null,
      relative: async () => null,
      installCsharp: async () => ({ ok: true }),
      emitDiagnostics: () => undefined,
      emitState: () => undefined,
      kill
    })
    await service.shutdown()
    expect(kill.mock.calls.map((call) => call[0])).toEqual([901, 902])
    expect(dispose).toHaveBeenCalledTimes(1)
  })
})

describe('language process crash', () => {
  it('sends every open document again, with its text including the edits, once the process is replaced', async () => {
    const { service, calls, emit } = setup()
    await service.open(open)
    await service.open({ ...open, path: 'src/b.ts', text: 'let b' })
    service.change({ folder: '/p', path: 'src/a.ts', version: 2, changes: [{ range: { start: { line: 0, character: 5 }, end: { line: 0, character: 5 } }, text: ' = 2' }] })
    service.close({ folder: '/p', path: 'src/b.ts' })
    calls.length = 0

    emit({ event: 'state', key: '*', state: 'stopped', message: 'The language process stopped unexpectedly.' })
    await vi.waitFor(() => expect(calls).toHaveLength(1))
    expect(calls[0]).toMatchObject({ op: 'open', version: 2, text: 'let a = 2', uri: expect.stringMatching(/src\/a\.ts$/) })
  })

  it('does not resend documents when only one server stops', async () => {
    const { service, calls, emit } = setup()
    await service.open(open)
    calls.length = 0
    emit({ event: 'state', key: spec.id, state: 'stopped' })
    await Promise.resolve()
    expect(calls).toHaveLength(0)
  })
})
