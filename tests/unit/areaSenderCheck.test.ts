import { describe, expect, it, vi } from 'vitest'
import { EXPLORER_IPC } from '../../src/shared/explorerIpc'
import { WORKBENCH_IPC } from '../../src/shared/workbenchIpc'

const handlers = new Map<string, (event: unknown, ...args: unknown[]) => unknown>()
vi.mock('electron', () => ({
  app: { getPath: vi.fn(() => '.'), on: vi.fn(), once: vi.fn() },
  ipcMain: { handle: vi.fn((channel: string, fn: (event: unknown, ...args: unknown[]) => unknown) => { handlers.set(channel, fn) }), on: vi.fn() },
  dialog: {}
}))

describe('area handlers answer only the application window', () => {
  it('refuses another sender and another frame in the profiler, testing, history, workbench and explorer areas', async () => {
    const mainFrame = {}
    const webContents = { mainFrame }
    const window = { isDestroyed: () => false, webContents }
    const context = { known: async () => null, window: () => window as never }
    const { registerProfilerIpc } = await import('../../src/main/profilerIpc')
    const { registerTestingIpc } = await import('../../src/main/testingIpc')
    const { registerLocalHistoryIpc } = await import('../../src/main/localHistoryIpc')
    const { registerWorkbenchIpc } = await import('../../src/main/workbenchIpc')
    const { registerExplorerIpc } = await import('../../src/main/explorerIpc')
    registerProfilerIpc(context)
    registerWorkbenchIpc(context)
    registerExplorerIpc(context)
    registerTestingIpc(context)
    registerLocalHistoryIpc(context)
    const channels = ['profiler:traces', 'testing:discover', 'localHistory:list', WORKBENCH_IPC.readFile, EXPLORER_IPC.list].filter((channel) => handlers.has(channel))
    expect(channels).toHaveLength(5)
    for (const channel of channels) {
      const handler = handlers.get(channel)!
      expect(() => handler({ sender: {}, senderFrame: mainFrame }, {})).toThrow(/application window/)
      expect(() => handler({ sender: webContents, senderFrame: {} }, {})).toThrow(/application window/)
      expect(() => handler({ sender: webContents, senderFrame: mainFrame }, {})).not.toThrow()
    }
  })
})
