import { expect, it, vi } from 'vitest'
import { IPC } from '../../src/shared/ipc'
import { registerServiceLogIpc } from '../../src/main/serviceLogIpc'

const handlers = vi.hoisted(() => new Map<string, (event: unknown, ...args: unknown[]) => unknown>())
const showOpenDialog = vi.hoisted(() => vi.fn(async () => ({ canceled: true, filePaths: [] })))
vi.mock('electron', () => ({
  ipcMain: { handle: (channel: string, handler: (event: unknown, ...args: unknown[]) => unknown) => handlers.set(channel, handler) },
  dialog: { showOpenDialog }
}))

it('restricts log picking and reading to the primary window and main frame', async () => {
  const contents = { mainFrame: {}, id: 1 }
  const owner = { isDestroyed: () => false, webContents: contents }
  registerServiceLogIpc(() => owner as never)
  const pick = handlers.get(IPC.pickServiceLog)!
  const read = handlers.get(IPC.readServiceLog)!
  for (const event of [{ sender: {}, senderFrame: contents.mainFrame }, { sender: contents, senderFrame: {} }]) {
    expect(await pick(event)).toBeNull()
    expect(await read(event, 'file')).toEqual({ output: '', error: 'Log access denied.' })
  }
  expect(showOpenDialog).not.toHaveBeenCalled()
  expect(await pick({ sender: contents, senderFrame: contents.mainFrame })).toBeNull()
  expect(showOpenDialog).toHaveBeenCalledOnce()
})
