import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it, vi } from 'vitest'

afterEach(() => { vi.resetModules(); vi.doUnmock('electron'); delete process.env.DAWSHA_TEST_STUB; delete process.env.DAWSHA_PROFILER_TOOLS; delete process.env.DAWSHA_PROFILER_EXPORT_TO })

describe('environment hooks for tests', () => {
  it('are read in development and in tests', async () => {
    process.env.DAWSHA_TEST_STUB = '/stub'
    vi.doMock('electron', () => ({ app: { isPackaged: false } }))
    const { testHook } = await import('../../src/main/testHooks')
    expect(testHook('DAWSHA_TEST_STUB')).toBe('/stub')
  })

  it('are ignored by a packaged app', async () => {
    process.env.DAWSHA_TEST_STUB = '/stub'
    vi.doMock('electron', () => ({ app: { isPackaged: true } }))
    const { testHook } = await import('../../src/main/testHooks')
    expect(testHook('DAWSHA_TEST_STUB')).toBeUndefined()
  })

  it('keep the profiler tool folder and the export target out of a packaged app', async () => {
    const dir = mkdtempSync(join(tmpdir(), 'dawsha-hook-'))
    try {
      const tool = join(dir, process.platform === 'win32' ? 'dotnet-trace.exe' : 'dotnet-trace')
      writeFileSync(tool, '')
      process.env.DAWSHA_PROFILER_TOOLS = dir
      vi.doMock('electron', () => ({ app: { isPackaged: false } }))
      expect(await (await import('../../src/main/profiler/backend')).toolFile('dotnet-trace')).toBe(tool)
      vi.resetModules()
      vi.doMock('electron', () => ({ app: { isPackaged: true } }))
      expect(await (await import('../../src/main/profiler/backend')).toolFile('dotnet-trace')).not.toBe(tool)
    } finally { rmSync(dir, { recursive: true, force: true }) }
  })

  it('read the export target only outside a packaged app', async () => {
    process.env.DAWSHA_PROFILER_EXPORT_TO = '/somewhere'
    vi.doMock('electron', () => ({ app: { isPackaged: true } }))
    expect((await import('../../src/main/testHooks')).testHook('DAWSHA_PROFILER_EXPORT_TO')).toBeUndefined()
  })
})
