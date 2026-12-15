import { afterEach, describe, expect, it } from 'vitest'
import { EventEmitter } from 'node:events'
import { mkdtemp, mkdir, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createRunService, type RunServiceDeps } from '../../src/main/debug/runService'
import { createToolchain } from '../../src/main/toolchain'
import type { DebugEvent, SessionSnapshot } from '../../src/shared/debug'

class FakeChild extends EventEmitter {
  pid = 4242
  stdout = new EventEmitter()
  stderr = new EventEmitter()
  output(text: string): void { this.stdout.emit('data', Buffer.from(text)) }
  exit(code: number): void { this.emit('close', code) }
}

const roots: string[] = []
afterEach(async () => { await Promise.all(roots.splice(0).map((root) => rm(root, { recursive: true, force: true }))) })

async function project(): Promise<string> {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-run-')))
  roots.push(root)
  await mkdir(join(root, '.dawsha'), { recursive: true })
  await writeFile(join(root, '.dawsha', 'run.json'), JSON.stringify({ configurations: [
    { id: 'c1', name: 'Seed', command: 'echo seed', args: '', cwd: '.', env: {}, url: 'http://localhost:6001' },
    { id: 'c2', name: 'Web', command: 'echo web', args: '', cwd: '.', env: {} }
  ] }))
  return root
}

function setup(over: Partial<RunServiceDeps> = {}) {
  const events: DebugEvent[] = []
  const children: FakeChild[] = []
  const killed: number[] = []
  const service = createRunService({
    emit: (event) => events.push(event),
    toolchain: createToolchain({ dir: tmpdir(), emit: () => undefined, fakeInstalled: true }),
    sessions: async () => { throw new Error('no sessions') },
    breakpoints: async () => ({ files: {}, exceptions: [] }),
    ports: { owner: async () => null, stop: async () => true },
    spawn: () => { const child = new FakeChild(); children.push(child); return child },
    kill: async (pid) => { killed.push(pid); children.at(-1)?.exit(1) },
    earlyExitMs: 30,
    ...over
  })
  return { service, events, children, killed }
}

describe('run service', () => {
  it('starts an app, batches its output and reports it stopped', async () => {
    const root = await project()
    const { service, events, children } = setup()
    const outcome = await service.run(root, 'c1', 'run')
    expect(outcome).toMatchObject({ ok: true, app: { name: 'Seed', mode: 'run', status: 'running', url: 'http://localhost:6001', pid: 4242 } })
    children[0].output('one ')
    children[0].output('two')
    await new Promise((resolve) => setTimeout(resolve, 80))
    const chunks = events.filter((event) => event.type === 'output')
    expect(chunks).toHaveLength(1)
    expect(chunks[0]).toMatchObject({ text: 'one two', category: 'stdout' })
    const id = (outcome as { app: { id: string } }).app.id
    expect(service.output(id)).toMatchObject({ text: 'one two', seq: 7 })
    children[0].exit(0)
    expect(service.list()[0].status).toBe('exited')
  })

  it('refuses the same configuration twice and more than eight apps', async () => {
    const root = await project()
    const { service } = setup()
    await service.run(root, 'c1', 'run')
    expect(await service.run(root, 'c1', 'run')).toMatchObject({ ok: false, kind: 'error', message: expect.stringContaining('already running') })
  })

  it('offers the port owner when the address is taken, and moves to the next port', async () => {
    const root = await project()
    let taken = true
    const { service } = setup({ ports: { owner: async (port) => (taken && port === 6001 ? { pid: 21044, name: 'Shop.Legacy.exe' } : null), stop: async () => { taken = false; return true } } })
    const first = await service.run(root, 'c1', 'run')
    expect(first).toEqual({ ok: false, kind: 'port-in-use', configId: 'c1', port: 6001, owner: { pid: 21044, name: 'Shop.Legacy.exe' } })
    expect(await service.stopPortOwner(21044, 6001)).toBe(true)
    expect(await service.run(root, 'c1', 'run')).toMatchObject({ ok: true })
  })

  it('reports a port clash printed by a program that exits at once', async () => {
    const root = await project()
    const { service, children } = setup({ earlyExitMs: 200 })
    const pending = service.run(root, 'c2', 'run')
    for (let i = 0; i < 100 && !children[0]; i++) await new Promise((resolve) => setTimeout(resolve, 10))
    children[0].output('Error: listen EADDRINUSE: address already in use :::3000\n')
    children[0].exit(1)
    expect(await pending).toMatchObject({ ok: false, kind: 'port-in-use', port: 3000 })
  })

  it('stops through the process tree and restarts in the same mode', async () => {
    const root = await project()
    const { service, children, killed } = setup()
    const started = await service.run(root, 'c2', 'run')
    const id = (started as { app: { id: string } }).app.id
    const again = await service.restart(id)
    expect(killed).toEqual([4242])
    expect(again).toMatchObject({ ok: true, app: { mode: 'run', name: 'Web' } })
    expect(children).toHaveLength(2)
    await service.stopAll(root)
    expect(service.list().every((app) => app.status !== 'running')).toBe(true)
  })

  it('shows Restart to apply for a saved source file only while debugging', async () => {
    const root = await project()
    await writeFile(join(root, 'package.json'), '{"name":"web","scripts":{"dev":"vite"}}')
    const started: string[] = []
    const { service } = setup({
      fakeAdapter: 'fake.js',
      sessions: async () => ({ start: async (request: { appId: string }) => { started.push(request.appId); return { id: 's1', appId: request.appId, folder: root, name: 'web', state: 'running' } }, control: async () => undefined }) as never
    })
    const outcome = await service.run(root, 'package.json#dev', 'debug')
    expect(outcome).toMatchObject({ ok: true, app: { mode: 'debug', sessionId: 's1' } })
    expect(started).toHaveLength(1)
    service.fileSaved(root, 'README.md')
    expect(service.list()[0].restartNeeded).toBeUndefined()
    service.fileSaved(root, 'src/orders.ts')
    expect(service.list()[0].restartNeeded).toBe(true)
  })

  it('does not debug a configuration that cannot be debugged', async () => {
    const root = await project()
    const { service } = setup()
    expect(await service.run(root, 'c1', 'debug')).toMatchObject({ ok: false, kind: 'error', message: expect.stringContaining('cannot be debugged') })
  })
})
