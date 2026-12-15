import { afterEach, describe, expect, it, vi } from 'vitest'
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { listConfigs } from '../../src/main/debug/configs'
import { createRunService } from '../../src/main/debug/runService'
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
})
