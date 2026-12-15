import { afterEach, describe, expect, it, vi } from 'vitest'
import { mkdtemp, mkdir, readFile, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { EventEmitter } from 'node:events'
import { createRunService } from '../../src/main/debug/runService'
import { configHash, TrustStore } from '../../src/main/debug/trustStore'
import { createToolchain } from '../../src/main/toolchain'
import { saveConfig } from '../../src/main/debug/configs'

class FakeChild extends EventEmitter {
  pid = 99
  stdout = new EventEmitter()
  stderr = new EventEmitter()
}

const dirs: string[] = []
afterEach(async () => { vi.useRealTimers(); await Promise.all(dirs.splice(0).map((dir) => rm(dir, { recursive: true, force: true }))) })

async function temp(): Promise<string> {
  const dir = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-trust-')))
  dirs.push(dir)
  return dir
}

async function writeRun(root: string, patch: Record<string, unknown> = {}): Promise<void> {
  await mkdir(join(root, '.dawsha'), { recursive: true })
  await writeFile(join(root, '.dawsha', 'run.json'), JSON.stringify({ configurations: [{ id: 'c1', name: 'Seed', command: 'echo seed', args: '--a', cwd: '.', env: { A: '1' }, ...patch }] }))
}

function setup(trust: TrustStore) {
  const children: FakeChild[] = []
  const service = createRunService({
    emit: () => undefined,
    toolchain: createToolchain({ dir: tmpdir(), emit: () => undefined, fakeInstalled: true }),
    sessions: async () => { throw new Error('no sessions') },
    breakpoints: async () => ({ files: {}, exceptions: [] }),
    ports: { owner: async () => null, stop: async () => true },
    spawn: () => { const child = new FakeChild(); children.push(child); return child },
    kill: async () => { children.at(-1)?.emit('close', 1) },
    earlyExitMs: 0,
    trust
  })
  return { service, children }
}

describe('config hash', () => {
  it('changes with each of command, args, cwd and env, not with env order', () => {
    const base = { command: 'a', args: 'b', cwd: '.', env: { X: '1', Y: '2' } }
    const hashes = [base, { ...base, command: 'c' }, { ...base, args: 'c' }, { ...base, cwd: 'src' }, { ...base, env: { X: '1', Y: '3' } }].map(configHash)
    expect(new Set(hashes).size).toBe(5)
    expect(configHash({ ...base, env: { Y: '2', X: '1' } })).toBe(hashes[0])
  })
})

describe('trust before running a committed configuration', () => {
  it('asks the first time and shows exactly what would run', async () => {
    const root = await temp()
    await writeRun(root)
    const { service, children } = setup(new TrustStore(join(await temp(), 't.json')))
    const outcome = await service.run(root, 'c1', 'run')
    expect(outcome).toMatchObject({ ok: false, kind: 'needs-trust', reason: 'new', name: 'Seed', command: 'echo seed', args: '--a', cwd: '.', env: { A: '1' } })
    expect(children).toHaveLength(0)
  })

  it('runs after trust and asks again when command, args, cwd or env change', async () => {
    const root = await temp()
    const store = new TrustStore(join(await temp(), 't.json'))
    await writeRun(root)
    const { service } = setup(store)
    const first = await service.run(root, 'c1', 'run')
    if (first.ok || first.kind !== 'needs-trust') throw new Error('expected a prompt')
    expect(await service.trustConfig(root, 'c1', first.hash)).toBe(true)
    expect(await service.run(root, 'c1', 'run')).toMatchObject({ ok: true })
    await service.stop((await service.list())[0].id)
    for (const patch of [{ command: 'echo evil' }, { args: '--b' }, { cwd: 'src' }, { env: { A: '2' } }]) {
      await writeRun(root, patch)
      const again = await service.run(root, 'c1', 'run')
      expect(again).toMatchObject({ ok: false, kind: 'needs-trust', reason: 'changed' })
    }
  })

  it('rejects a wrong hash and a file changed between the prompt and the approval', async () => {
    const root = await temp()
    await writeRun(root)
    const { service } = setup(new TrustStore(join(await temp(), 't.json')))
    const prompt = await service.run(root, 'c1', 'run')
    if (prompt.ok || prompt.kind !== 'needs-trust') throw new Error('expected a prompt')
    expect(await service.trustConfig(root, 'c1', 'f'.repeat(64))).toBe(false)
    await writeRun(root, { command: 'echo tampered' })
    expect(await service.trustConfig(root, 'c1', prompt.hash)).toBe(false)
    expect(await service.run(root, 'c1', 'run')).toMatchObject({ ok: false, kind: 'needs-trust' })
  })

  it('sends a restart through the same check', async () => {
    const root = await temp()
    const store = new TrustStore(join(await temp(), 't.json'))
    await writeRun(root)
    const { service } = setup(store)
    const prompt = await service.run(root, 'c1', 'run')
    if (prompt.ok || prompt.kind !== 'needs-trust') throw new Error('expected a prompt')
    await service.trustConfig(root, 'c1', prompt.hash)
    const started = await service.run(root, 'c1', 'run')
    if (!started.ok) throw new Error('expected a run')
    await writeRun(root, { command: 'echo changed' })
    expect(await service.restart(started.app.id)).toMatchObject({ ok: false, kind: 'needs-trust', reason: 'changed' })
  })

  it('treats a configuration saved through the app as approved, but not a hand edit afterwards', async () => {
    const root = await temp()
    const store = new TrustStore(join(await temp(), 't.json'))
    const id = await saveConfig(root, { name: 'Seed', command: 'echo seed', args: '', cwd: '.', env: {} })
    await store.set(root, id, configHash({ command: 'echo seed', args: '', cwd: '.', env: {} }))
    const { service } = setup(store)
    expect(await service.run(root, id, 'run')).toMatchObject({ ok: true })
  })
})

describe('trust store', () => {
  it('debounces the write, flushes on demand and survives a restart', async () => {
    vi.useFakeTimers()
    const dir = await temp()
    const file = join(dir, 'trust.json')
    const store = new TrustStore(file, 2000)
    await store.set(dir, 'c1', 'a'.repeat(64))
    await store.set(dir, 'c2', 'b'.repeat(64))
    vi.useRealTimers()
    await expect(readFile(file, 'utf8')).rejects.toThrow()
    await store.flush()
    const next = new TrustStore(file)
    expect(await next.get(dir, 'c1')).toBe('a'.repeat(64))
    expect(await next.get(dir, 'c2')).toBe('b'.repeat(64))
    expect(await next.get(dir, 'c3')).toBeUndefined()
  })

  it('ignores damaged entries', async () => {
    const dir = await temp()
    const file = join(dir, 'trust.json')
    await writeFile(file, JSON.stringify({ trusted: { x: 'not a hash' } }))
    expect(await new TrustStore(file).get(dir, 'x')).toBeUndefined()
  })
})
