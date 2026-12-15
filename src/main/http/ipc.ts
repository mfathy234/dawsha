import { ipcMain, type BrowserWindow } from 'electron'
import type { HttpApi } from '../../shared/http/api'
import { HTTP_EVENTS, HTTP_IPC } from '../../shared/http/ipc'
import type { MockHit } from '../../shared/http/types'
import { validateHttpCall } from './validation'

/** Calls to a mock reach the window at most four times a second, and only while it is visible; the full log is read back on demand. */
const MOCK_PUSH_MS = 250
const MOCK_PUSH_BATCH = 50

export function registerHttpIpc(getWindow: () => BrowserWindow | null, api: HttpApi): () => void {
  const channels: string[] = []
  for (const method of Object.keys(HTTP_IPC) as (keyof HttpApi)[]) {
    if ((HTTP_EVENTS as readonly string[]).includes(method)) continue
    const channel = HTTP_IPC[method]; channels.push(channel)
    ipcMain.handle(channel, (event, ...args: unknown[]) => {
      const window = getWindow()
      if (!window || window.isDestroyed() || event.sender !== window.webContents || event.senderFrame !== window.webContents.mainFrame) throw new Error('HTTP requests must come from the app window')
      validateHttpCall(method, args)
      if (method === 'send') { const caller = (args[0] as { caller?: { paneId?: string } }).caller; args[0] = { ...(args[0] as object), caller: caller?.paneId ? { kind: 'user', paneId: caller.paneId } : { kind: 'user' } } }
      return (api[method] as (...args: unknown[]) => unknown).apply(api, args)
    })
  }
  const forward = (method: keyof typeof HTTP_IPC, ...args: unknown[]): void => {
    const window = getWindow(); if (window && !window.isDestroyed()) window.webContents.send(HTTP_IPC[method], ...args)
  }
  const queued: Array<[string, MockHit]> = []
  let flushTimer: ReturnType<typeof setTimeout> | null = null
  const flushHits = (): void => {
    flushTimer = null
    const window = getWindow()
    const batch = queued.splice(0).slice(-MOCK_PUSH_BATCH)
    if (!window || window.isDestroyed() || !window.isVisible() || window.isMinimized()) return
    for (const [id, hit] of batch) forward('onMockHit', id, hit)
  }
  const pushHit = (id: string, hit: MockHit): void => {
    queued.push([id, hit])
    if (queued.length > MOCK_PUSH_BATCH * 2) queued.splice(0, queued.length - MOCK_PUSH_BATCH)
    if (!flushTimer) flushTimer = setTimeout(flushHits, MOCK_PUSH_MS)
  }
  const stops = [
    api.onRunProgress(value => forward('onRunProgress', value)), api.onMockHit(pushHit),
    api.onWsEvent(value => forward('onWsEvent', value)), api.onApproval(value => forward('onApproval', value)),
    api.onHistory(value => forward('onHistory', value)), api.onWorkspaceChanged(value => forward('onWorkspaceChanged', value))
  ]
  return () => { if (flushTimer) clearTimeout(flushTimer); for (const stop of stops) stop(); for (const channel of channels) ipcMain.removeHandler(channel) }
}
