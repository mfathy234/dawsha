import { EventEmitter } from 'node:events'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { listConfigs } from '../../src/main/debug/configs'
import { createRunService } from '../../src/main/debug/runService'
import { createBuildLane } from '../../src/main/buildLane'
import { createToolchain } from '../../src/main/toolchain'

const roots: string[] = []
afterEach(async () => { await Promise.all(roots.splice(0).map((root) => rm(root, { recursive: true, force: true }))) })

describe('stopping a start that is still waiting', () => {
  it('does not start the debugger once Stop was pressed while the breakpoints were loading', async () => {
    const root = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-cancel-')))
    roots.push(root)
    await writeFile(join(root, 'package.json'), JSON.stringify({ scripts: { dev: 'node server.js' } }))
    const config = (await listConfigs(root)).configs.find((item) => item.canDebug)
    expect(config).toBeDefined()
    let release!: () => void
    const gate = new Promise<void>((resolve) => { release = resolve })
    const start = vi.fn(async () => ({ id: 's1' }))
    const control = vi.fn(async () => undefined)
    const service = createRunService({
      emit: () => undefined,
      toolchain: createToolchain({ dir: tmpdir(), emit: () => undefined, fakeInstalled: true }),
      sessions: async () => ({ start, control }) as never,
      breakpoints: async () => { await gate; return { files: {}, exceptions: [] } },
      ports: { owner: async () => null, stop: async () => true },
      spawn: vi.fn() as never,
      kill: async () => undefined,
      fakeAdapter: join(root, 'fake.js'),
      earlyExitMs: 10
    })
    const outcome = service.run(root, config!.id, 'debug')
    await vi.waitFor(() => expect(service.list()).toHaveLength(1))
    await service.stop(service.list()[0].id)
    release()
    expect(await outcome).toMatchObject({ ok: false, kind: 'error', message: expect.stringContaining('Stopped') })
    expect(start).not.toHaveBeenCalled()
    expect(service.list()[0].status).toBe('exited')
  })

  it('does not run dotnet build for a start that was stopped while it waited for the build lane', async () => {
    const root = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-cancel-lane-')))
    roots.push(root)
    await writeFile(join(root, 'App.csproj'), '<Project Sdk="Microsoft.NET.Sdk.Web"><PropertyGroup><TargetFramework>net9.0</TargetFramework></PropertyGroup></Project>')
    const config = (await listConfigs(root)).configs.find((item) => item.canDebug)
    expect(config).toBeDefined()
    const lane = createBuildLane()
    const busy = await lane.acquire(root)
    const spawn = vi.fn()
    const service = createRunService({
      emit: () => undefined,
      toolchain: createToolchain({ dir: tmpdir(), emit: () => undefined, fakeInstalled: true }),
      sessions: async () => ({ start: vi.fn(), control: vi.fn() }) as never,
      breakpoints: async () => ({ files: {}, exceptions: [] }),
      ports: { owner: async () => null, stop: async () => true },
      spawn: spawn as never,
      kill: async () => undefined,
      lane,
      fakeAdapter: join(root, 'fake.js'),
      earlyExitMs: 10
    })
    const outcome = service.run(root, config!.id, 'debug')
    await vi.waitFor(() => expect(service.list()).toHaveLength(1))
    await service.stop(service.list()[0].id)
    busy()
    expect(await outcome).toMatchObject({ ok: false, message: expect.stringContaining('Stopped') })
    expect(spawn).not.toHaveBeenCalled()
  })
})

describe('a single test run', () => {
  it('is only started for debugging', async () => {
    const root = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-test-mode-')))
    roots.push(root)
    const service = createRunService({
      emit: () => undefined,
      toolchain: createToolchain({ dir: tmpdir(), emit: () => undefined, fakeInstalled: true }),
      sessions: async () => ({ start: vi.fn(), control: vi.fn() }) as never,
      breakpoints: async () => ({ files: {}, exceptions: [] }),
      ports: { owner: async () => null, stop: async () => true },
      spawn: vi.fn() as never,
      kill: async () => undefined,
      earlyExitMs: 10
    })
    const outcome = await service.run(root, 'x', 'run', { test: { framework: 'vitest', file: 'a.test.ts', name: 'a' } })
    expect(outcome).toMatchObject({ ok: false, message: expect.stringContaining('only be debugged') })
  })
})

describe('builds and the build lane', () => {
  const csproj = '<Project Sdk="Microsoft.NET.Sdk.Web"><PropertyGroup><TargetFramework>net9.0</TargetFramework></PropertyGroup></Project>'
  const serviceFor = (root: string, extra: Record<string, unknown>) => createRunService({
    emit: () => undefined,
    toolchain: createToolchain({ dir: tmpdir(), emit: () => undefined, fakeInstalled: true }),
    sessions: async () => ({ start: vi.fn(), control: vi.fn() }) as never,
    breakpoints: async () => ({ files: {}, exceptions: [] }),
    ports: { owner: async () => null, stop: async () => true },
    kill: async () => undefined,
    fakeAdapter: join(root, 'fake.js'),
    earlyExitMs: 10,
    ...extra
  } as never)

  it('hands the build lane back when a queued Hot Reload is stopped', async () => {
    const root = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-hot-lane-')))
    roots.push(root)
    await writeFile(join(root, 'App.csproj'), csproj)
    const config = (await listConfigs(root)).configs.find((item) => item.canHot)
    expect(config).toBeDefined()
    const lane = createBuildLane()
    const busy = await lane.acquire(root)
    const spawn = vi.fn()
    const service = serviceFor(root, { lane, spawn })
    const outcome = service.run(root, config!.id, 'hot')
    await vi.waitFor(() => expect(service.list()).toHaveLength(1))
    await service.stop(service.list()[0].id)
    busy()
    expect(await outcome).toMatchObject({ ok: false, message: expect.stringContaining('Stopped') })
    await vi.waitFor(() => expect(lane.busy(root)).toBe(false))
    expect(spawn).not.toHaveBeenCalled()
  })

  it('treats a failed build as failed even when only a warning was parsed, and never starts the old program', async () => {
    const root = await realpath(await mkdtemp(join(tmpdir(), 'dawsha-build-exit-')))
    roots.push(root)
    await writeFile(join(root, 'App.csproj'), csproj)
    const config = (await listConfigs(root)).configs.find((item) => item.canDebug)
    expect(config).toBeDefined()
    const launched: string[][] = []
    const spawn = vi.fn((_file: string, args: string[]) => {
      launched.push(args)
      const child = new EventEmitter() as EventEmitter & { stdout: EventEmitter; stderr: EventEmitter; pid: number }
      child.stdout = new EventEmitter()
      child.stderr = new EventEmitter()
      child.pid = 4242
      setTimeout(() => {
        child.stdout.emit('data', Buffer.from(`${join(root, 'Program.cs')}(3,5): warning CS0168: The variable 'x' is declared but never used [${join(root, 'App.csproj')}]\n`))
        child.emit('close', 1)
      }, 5)
      return child
    })
    const start = vi.fn()
    const outcome = await serviceFor(root, { spawn, sessions: async () => ({ start, control: vi.fn() }) }).run(root, config!.id, 'debug')
    expect(outcome).toMatchObject({ ok: false, kind: 'build-failed' })
    expect((outcome as { problems: Array<{ severity: string }> }).problems.some((problem) => problem.severity === 'error')).toBe(true)
    expect(launched).toHaveLength(1)
    expect(start).not.toHaveBeenCalled()
  })
})
