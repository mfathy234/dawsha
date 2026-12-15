import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const watchers: Array<(folder: string, paths: string[]) => void> = []
const runs: Array<{ folder: string }> = []

vi.mock('../../src/renderer/api', () => ({
  api: {
    onFilesChanged: (cb: (folder: string, paths: string[]) => void) => { watchers.push(cb); return () => undefined },
    testing: {
      onEvent: () => () => undefined,
      discover: async () => ({ ok: true, tests: [], frameworks: [], truncated: false }),
      run: async (request: { folder: string }) => { runs.push(request); return { ok: true } },
      cancel: async () => undefined,
      coverage: async () => ({ ok: false, error: 'none' })
    }
  }
}))
vi.mock('../../src/renderer/actions', () => ({ saveSettings: async () => undefined }))
vi.mock('../../src/renderer/state', () => ({
  store: { state: { settings: { filesTesting: { coverage: false, rerunOnSave: true } } }, set: () => undefined }
}))

import { TestSession } from '../../src/renderer/files/testing/testSession'

const flush = async (): Promise<void> => { for (let i = 0; i < 5; i++) await Promise.resolve() }

describe('rerun on save', () => {
  let folder = '/work/a'
  let session: TestSession

  beforeEach(() => {
    vi.useFakeTimers()
    vi.stubGlobal('window', { setTimeout: globalThis.setTimeout.bind(globalThis), clearTimeout: globalThis.clearTimeout.bind(globalThis) })
    watchers.length = 0
    runs.length = 0
    folder = '/work/a'
    session = new TestSession({ folder: () => folder })
    session.syncFolder()
    session.model.setAuthoritative([{ id: 'T.One', framework: 'dotnet', name: 'One', group: 'T', file: 'src/a.cs' }])
    session.listen(true)
  })

  afterEach(() => {
    session.dispose()
    vi.useRealTimers()
    vi.unstubAllGlobals()
  })

  it('reruns the last run in the same checkout', async () => {
    await session.run('all')
    session.model.finish()
    runs.length = 0
    watchers[0]('/work/a', ['docs/readme.md'])
    await vi.advanceTimersByTimeAsync(1000)
    await flush()
    expect(runs).toHaveLength(1)
  })

  it('ignores a change reported for another checkout', async () => {
    await session.run('all')
    session.model.finish()
    runs.length = 0
    watchers[0]('/work/b', ['docs/readme.md'])
    await vi.advanceTimersByTimeAsync(1000)
    await flush()
    expect(runs).toHaveLength(0)
  })

  it('does not rerun a previous project run after the folder changed', async () => {
    await session.run('all')
    session.model.finish()
    runs.length = 0
    folder = '/work/b'
    watchers[0]('/work/b', ['docs/readme.md'])
    await vi.advanceTimersByTimeAsync(1000)
    await flush()
    expect(runs).toHaveLength(0)
  })

  it('drops a pending rerun when the folder changes before it fires', async () => {
    await session.run('all')
    session.model.finish()
    runs.length = 0
    watchers[0]('/work/a', ['docs/readme.md'])
    folder = '/work/b'
    session.syncFolder()
    await vi.advanceTimersByTimeAsync(1000)
    await flush()
    expect(runs).toHaveLength(0)
  })
})
