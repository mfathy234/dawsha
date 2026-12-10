import { beforeEach, expect, it, vi } from 'vitest'
const handlers = vi.hoisted(() => new Map<string, (event: unknown, ...args: unknown[]) => unknown>())
vi.mock('electron', () => ({ ipcMain: { handle: (channel: string, handler: (event: unknown, ...args: unknown[]) => unknown) => handlers.set(channel, handler), removeHandler: (channel: string) => handlers.delete(channel) } }))
import { registerHttpIpc } from '../../src/main/http/ipc'
import { HTTP_IPC } from '../../src/shared/http/ipc'
import type { HttpApi } from '../../src/shared/http/api'

beforeEach(() => handlers.clear())
it('refuses subframes and validates input before invoking the service', async () => {
  const frame = {}; const contents = { mainFrame: frame, send: vi.fn() }
  const load = vi.fn(async () => ({})); const send = vi.fn(async () => ({}))
  const noop = () => () => undefined
  const api = { load, send, onRunProgress: noop, onMockHit: noop, onWsEvent: noop, onApproval: noop, onHistory: noop, onWorkspaceChanged: noop } as unknown as HttpApi
  const stop = registerHttpIpc(() => ({ isDestroyed: () => false, webContents: contents }) as never, api)
  const invoke = handlers.get(HTTP_IPC.load)!
  await expect(Promise.resolve().then(() => invoke({ sender: contents, senderFrame: {} }, null))).rejects.toThrow('window')
  await expect(Promise.resolve().then(() => invoke({ sender: contents, senderFrame: frame }, 42))).rejects.toThrow('Invalid')
  await invoke({ sender: contents, senderFrame: frame }, null)
  expect(load).toHaveBeenCalledWith(null)
  stop(); expect(handlers.size).toBe(0)
})
