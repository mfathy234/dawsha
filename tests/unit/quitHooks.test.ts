import { describe, expect, it, vi } from 'vitest'

const app = { getPath: vi.fn(() => '.'), on: vi.fn(), once: vi.fn() }
vi.mock('electron', () => ({ app, ipcMain: { handle: vi.fn(), on: vi.fn() }, utilityProcess: { fork: vi.fn() }, ipcRenderer: { invoke: vi.fn(), on: vi.fn(), send: vi.fn(), removeListener: vi.fn() } }))

describe('quit hooks of the Files areas', () => {
  it('register no before-quit or will-quit listener and leave the stops to the confirmed shutdown', async () => {
    const { registerAreaIpc } = await import('../../src/main/areaIpc')
    const { registerDbIpc } = await import('../../src/main/dbIpc')
    const { areaShutdowns } = await import('../../src/main/areaShutdown')
    registerAreaIpc({ known: async () => null, window: () => null })
    registerDbIpc(() => null)
    const events = [...app.on.mock.calls, ...app.once.mock.calls].map((call) => call[0])
    expect(events).not.toContain('before-quit')
    expect(events).not.toContain('will-quit')
    expect(areaShutdowns().map(([name]) => name)).toEqual(expect.arrayContaining(['debugger', 'database connections', 'test runs']))
  })

  it('stops a language process that never answers within a second', async () => {
    const { createLspHostClient } = await import('../../src/main/lsp/hostClient')
    const kill = vi.fn()
    const client = createLspHostClient(() => ({ postMessage: () => undefined, onMessage: () => undefined, onExit: () => undefined, kill }))
    void client.call({ op: 'ensure', spec: {} as never })
    const started = Date.now()
    await client.shutdown(50)
    expect(Date.now() - started).toBeLessThan(1000)
    expect(kill).toHaveBeenCalled()
  })
})
