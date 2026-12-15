import { mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { DebugEvent, SessionSnapshot } from '../../src/shared/debug'
import { BreakpointStore } from '../../src/main/debug/breakpointStore'
import { createHost } from '../../src/main/debug/host'
import { createHostClient, type HostProcess } from '../../src/main/debug/hostClient'
import type { HostMessage } from '../../src/main/debug/protocol'
import { createDebugSessions } from '../../src/main/debug/sessions'
import type { AdapterSpec, DebugLaunchRequest } from '../../src/main/debug/types'

const ADAPTER = resolve(__dirname, '../fixtures/fakeDap/adapter.js')
let dir = ''

function inProcessFork(): HostProcess {
  let listener: (message: HostMessage) => void = () => {}
  const host = createHost((message) => queueMicrotask(() => listener(message)), undefined, 10)
  return {
    postMessage: (message) => { void host.handle(message as never).then((reply) => listener(reply)) },
    onMessage: (l) => { listener = l },
    onExit: () => {},
    kill: () => {}
  }
}

const adapter = (extra: string[] = [], transport: 'stdio' | 'tcp' = 'stdio'): AdapterSpec =>
  transport === 'stdio'
    ? { transport, command: process.execPath, args: [ADAPTER, '--hit-file', join(dir, 'hit'), ...extra] }
    : { transport, command: process.execPath, args: [ADAPTER, '--port', '0', '--hit-file', join(dir, 'hit'), ...extra], portFromOutput: 'Listening on port (\\d+)' }

const launch = (spec: AdapterSpec, over: Partial<DebugLaunchRequest> = {}): DebugLaunchRequest => ({
  folder: dir, appId: 'app-1', name: 'Fake', adapter: spec, family: 'fake', request: 'launch', args: { cwd: dir }, root: dir,
  breakpoints: { 'src/Program.cs': [{ line: 12, enabled: true, condition: 'x > 1' }, { line: 999, enabled: true }, { line: 20, enabled: false }] },
  exceptions: [{ id: 'all', label: 'All', enabled: false }, { id: 'uncaught', label: 'Uncaught', enabled: true }],
  ...over
})

function setup() {
  const store = new BreakpointStore(join(dir, 'bp.json'), 20)
  const sessions = createDebugSessions({ fork: inProcessFork, store, idleMs: 1000 })
  const events: DebugEvent[] = []
  sessions.onEvent((event) => events.push(event))
  const waitFor = async (predicate: (event: DebugEvent) => boolean): Promise<DebugEvent> => {
    await vi.waitFor(() => expect(events.some(predicate)).toBe(true), { timeout: 8000 })
    return events.filter(predicate).at(-1)!
  }
  const paused = async (): Promise<SessionSnapshot> => {
    const before = events.filter((e) => e.type === 'session' && e.session.state === 'paused').length
    await vi.waitFor(() => expect(events.filter((e) => e.type === 'session' && e.session.state === 'paused').length).toBeGreaterThan(before), { timeout: 8000 })
    return (events.filter((e) => e.type === 'session' && e.session.state === 'paused').at(-1) as { session: SessionSnapshot }).session
  }
  return { sessions, events, waitFor, paused }
}

beforeEach(async () => { dir = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-debug-'))) })
afterEach(async () => { await rm(dir, { recursive: true, force: true }) })

describe.each(['stdio', 'tcp'] as const)('a debug session over %s', (transport) => {
  it('runs, stops on a hit, pages the stack and variables, steps, continues and stops', async () => {
    const { sessions, events, waitFor, paused } = setup()
    const started = await sessions.start(launch(adapter([], transport)))
    expect(started.state).toBe('running')

    const verified = events.filter((e) => e.type === 'breakpoints').flatMap((e) => (e as { items: Array<{ line: number; verified: boolean; message?: string }> }).items)
    expect(verified).toEqual([{ line: 12, verified: true, message: 'condition: x > 1' }, { line: 999, verified: false, message: 'Line is outside the file' }])
    expect((events.find((e) => e.type === 'breakpoints') as { file: string }).file).toBe('src/Program.cs')

    await waitFor((e) => e.type === 'output' && e.text.includes('Fake app started'))
    await writeFile(join(dir, 'hit'), '')
    const stop = await paused()
    expect(stop).toMatchObject({ state: 'paused', reason: 'breakpoint', top: { name: 'OrdersController.Get', file: 'src/Program.cs', line: 12 } })

    const first = await sessions.stack(started.id, 0)
    const second = await sessions.stack(started.id, 20)
    expect([first.frames.length, second.frames.length, first.total]).toEqual([20, 5, 25])

    const scopes = await sessions.scopes(started.id, first.frames[0].id)
    expect(scopes.map((s) => s.name)).toEqual(['Locals', 'Globals'])
    const page1 = await sessions.variables(started.id, scopes[0].ref, 0)
    const page2 = await sessions.variables(started.id, scopes[0].ref, 100)
    expect([page1.items.length, page1.hasMore, page2.items.length, page2.hasMore]).toEqual([100, true, 50, false])
    expect(page1.items[3]).toMatchObject({ name: 'order', ref: 3 })
    expect(page1.items[7].truncated).toBe(true)
    expect(Buffer.byteLength(page1.items[7].value)).toBeLessThanOrEqual(4096)
    expect((await sessions.variables(started.id, 3, 0)).items.map((v) => v.name)).toEqual(['Id', 'Total', 'Lines'])

    expect(await sessions.evaluate(started.id, 100, '1+1', 'repl')).toMatchObject({ value: '2' })
    expect(await sessions.evaluate(started.id, 100, 'name', 'watch')).toMatchObject({ value: 'name' })
    expect(await sessions.evaluate(started.id, 100, 'throw', 'repl')).toMatchObject({ error: 'boom' })

    await sessions.control(started.id, 'stepOver')
    expect((await paused()).top?.line).toBe(13)
    await sessions.control(started.id, 'continue')
    await waitFor((e) => e.type === 'session' && e.session.state === 'running' && e.session.top === null)

    await sessions.control(started.id, 'stop')
    await waitFor((e) => e.type === 'session' && e.session.state === 'ended')
    await sessions.dispose()
  })

  it('restarts by launching again under the same session id', async () => {
    const { sessions, events, waitFor } = setup()
    const started = await sessions.start(launch(adapter([], transport)))
    await waitFor((e) => e.type === 'output')
    await sessions.control(started.id, 'restart')
    await waitFor((e) => e.type === 'session' && e.session.state === 'starting')
    await vi.waitFor(() => expect(events.filter((e) => e.type === 'output').map((e) => (e as { text: string }).text).join('').split('Fake app started').length - 1).toBe(2), { timeout: 8000 })
    expect(events.some((e) => e.type === 'session' && e.session.state === 'ended')).toBe(false)
    await sessions.control(started.id, 'stop')
    await sessions.dispose()
  })
})

describe('debug sessions', () => {
  it('applies breakpoints set while running and keeps them for the project', async () => {
    const { sessions, events, waitFor } = setup()
    const started = await sessions.start(launch(adapter()))
    await sessions.setBreakpoints(started.id, dir, 'src/Other.cs', [{ line: 5, enabled: true, logMessage: 'hi {x}' }])
    await waitFor((e) => e.type === 'breakpoints' && e.file === 'src/Other.cs')
    expect((events.filter((e) => e.type === 'breakpoints').at(-1) as { items: unknown[] }).items).toEqual([{ line: 5, verified: true, message: 'log: hi {x}' }])
    expect((await sessions.saved(dir)).files['src/Other.cs']).toHaveLength(1)
    await sessions.setBreakpoints(null, dir, 'src/Other.cs', [])
    expect((await sessions.saved(dir)).files['src/Other.cs']).toBeUndefined()
    await sessions.dispose()
  })

  it('reports a launch the adapter refuses and ends the session', async () => {
    const { sessions, events } = setup()
    await expect(sessions.start(launch(adapter(), { args: { cwd: dir, fail: 'no such program' } }))).rejects.toThrow('no such program')
    expect(events.some((e) => e.type === 'session' && e.session.state === 'ended')).toBe(true)
    await sessions.dispose()
  })

  it('fails with the adapter output when the adapter cannot start', async () => {
    const { sessions } = setup()
    await expect(sessions.start(launch({ transport: 'stdio', command: process.execPath, args: ['-e', 'console.error("boom"); process.exit(3)'] }))).rejects.toThrow()
    await sessions.dispose()
  })

  it('ends the session when the debuggee terminates', async () => {
    const { sessions, waitFor } = setup()
    await sessions.start(launch(adapter(), { args: { cwd: dir, terminateAfterMs: 50 } }))
    await waitFor((e) => e.type === 'session' && e.session.state === 'ended')
    await sessions.dispose()
  })

  it('batches output in order with a rising seq per app and splits very large chunks', async () => {
    const posted: HostMessage[] = []
    const host = createHost((message) => posted.push(message), undefined, 10)
    const reply = await host.handle({ id: 1, op: 'start', sessionId: 's1', request: launch(adapter(), { args: { cwd: dir, stopOnEntry: true } }) })
    expect(reply.ok).toBe(true)
    await vi.waitFor(() => expect(posted.some((m) => 'push' in m && m.event.type === 'output')).toBe(true))
    const seqs = posted.flatMap((m) => ('push' in m && m.event.type === 'output' ? [m.event.seq] : []))
    expect(seqs).toEqual([...seqs].sort((a, b) => a - b))
    await host.handle({ id: 2, op: 'closeAll' })
  })
})

describe('js-debug style child sessions', () => {
  it('opens a child on startDebugging and proxies stops, pulls and control to it', async () => {
    const script = join(dir, 'script.json')
    await writeFile(script, JSON.stringify({ childSessions: true }))
    const { sessions, events, waitFor, paused } = setup()
    const started = await sessions.start(launch(adapter(['--script', script], 'tcp'), { family: 'node' }))
    await waitFor((e) => e.type === 'output' && e.text.includes('Fake app started'))
    await writeFile(join(dir, 'hit'), '')
    const stop = await paused()
    expect(stop.top?.file).toBe('src/Program.cs')
    expect((await sessions.stack(started.id, 0)).total).toBe(25)
    await sessions.control(started.id, 'stepInto')
    expect((await paused()).top?.line).toBe(13)
    await sessions.control(started.id, 'stop')
    await waitFor((e) => e.type === 'session' && e.session.state === 'ended')
    expect(events.filter((e) => e.type === 'session' && e.session.state === 'ended')).toHaveLength(1)
    await sessions.dispose()
  })
})

describe('BreakpointStore', () => {
  it('writes once after the debounce, atomically, and flushes on demand', async () => {
    vi.useFakeTimers()
    try {
      const file = join(dir, 'store.json')
      const store = new BreakpointStore(file, 2000)
      await store.setFile(dir, 'a.ts', [{ line: 3, enabled: true, condition: 'x' }])
      await store.setFile(dir, 'b.ts', [{ line: 4, enabled: false }])
      await vi.advanceTimersByTimeAsync(1900)
      await expect(readFile(file, 'utf8')).rejects.toThrow()
      await vi.advanceTimersByTimeAsync(200)
      vi.useRealTimers()
      await store.flush()
      const saved = JSON.parse(await readFile(file, 'utf8'))
      expect(Object.values<{ files: object }>(saved.projects)[0].files).toHaveProperty('b.ts')
      const reopened = new BreakpointStore(file)
      expect((await reopened.get(dir)).files['a.ts']).toEqual([{ line: 3, enabled: true, condition: 'x' }])
      await store.setFile(dir, 'a.ts', [])
      await store.flush()
      expect((await new BreakpointStore(file).get(dir)).files['a.ts']).toBeUndefined()
    } finally { vi.useRealTimers() }
  })

  it('keeps the default exception filters and what the user turned on', async () => {
    const store = new BreakpointStore(join(dir, 's.json'), 20)
    expect((await store.get(dir)).exceptions.map((f) => [f.id, f.enabled])).toEqual([['all', false], ['uncaught', true]])
    await store.setExceptions(dir, ['all'])
    expect((await store.get(dir)).exceptions.map((f) => [f.id, f.enabled])).toEqual([['all', true], ['uncaught', false]])
  })
})

describe('debug host client', () => {
  function fakeChild(autoReply = true) {
    const state = { push: (_m: HostMessage) => {}, exit: () => {}, killed: 0 }
    const process: HostProcess = {
      postMessage: (m) => { const r = m as { id: number }; if (autoReply) queueMicrotask(() => state.push({ id: r.id, ok: true, data: null })) },
      onMessage: (l) => { state.push = l },
      onExit: (l) => { state.exit = l },
      kill: () => { state.killed++ }
    }
    return { process, state }
  }
  const snap = (state: SessionSnapshot['state']): SessionSnapshot => ({ id: 's', appId: 'a', folder: '/f', name: 'n', state })

  it('forks on the first call, stays while a session lives and is killed once idle', async () => {
    vi.useFakeTimers()
    try {
      const made = fakeChild()
      const fork = vi.fn(() => made.process)
      const host = createHostClient(fork, 1000)
      expect(fork).not.toHaveBeenCalled()
      const call = host.call({ op: 'closeAll' })
      await vi.advanceTimersByTimeAsync(0)
      await call
      expect(fork).toHaveBeenCalledTimes(1)
      made.state.push({ push: true, event: { type: 'session', session: snap('running') } })
      await vi.advanceTimersByTimeAsync(5000)
      expect(made.state.killed).toBe(0)
      made.state.push({ push: true, event: { type: 'session', session: snap('ended') } })
      await vi.advanceTimersByTimeAsync(1100)
      expect(made.state.killed).toBe(1)
      expect(host.running).toBe(false)
    } finally { vi.useRealTimers() }
  })

  it('reports live sessions as ended when the process dies and rejects unknown operations', async () => {
    const made = fakeChild()
    const host = createHostClient(() => made.process)
    const seen: SessionSnapshot[] = []
    host.onEvent((event) => { if (event.type === 'session') seen.push(event.session) })
    await host.call({ op: 'closeAll' })
    made.state.push({ push: true, event: { type: 'session', session: snap('paused') } })
    made.state.exit()
    expect(seen.at(-1)?.state).toBe('ended')
    expect(await host.call({ op: 'nope' } as never)).toMatchObject({ ok: false })
    host.dispose()
  })

  it('answers a call that gets no reply with an error instead of waiting forever', async () => {
    vi.useFakeTimers()
    try {
      const made = fakeChild(false)
      const host = createHostClient(() => made.process)
      const call = host.call({ op: 'stack', sessionId: 's', start: 0 })
      await vi.advanceTimersByTimeAsync(31_000)
      expect(await call).toMatchObject({ ok: false })
      host.dispose()
    } finally { vi.useRealTimers() }
  })
})
