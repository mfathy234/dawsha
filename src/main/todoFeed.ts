/** Watches the to-do list of each open Claude and Codex session and pushes only what changed to the main window. */
import { ipcMain, type BrowserWindow, type IpcMainEvent } from 'electron'
import { TODO_FEED_IPC, TODO_FEED_MAX, TODO_POLL_MS, diffTodoFeed, todoProgress, type TodoChange, type TodoFeedRequest, type TodoProgress } from '../shared/todoFeed'
import { inventoryAgent } from '../shared/chatInventory'
import { sessionInventory } from './chatInventory'

export type ReadInventory = typeof sessionInventory

/** Requests from the page, checked field by field: each names a log to read. */
export function validTodoRequests(raw: unknown): TodoFeedRequest[] {
  if (!Array.isArray(raw)) return []
  const requests: TodoFeedRequest[] = []
  for (const item of raw.slice(0, TODO_FEED_MAX)) {
    if (typeof item !== 'object' || item === null) continue
    const { paneId, agent, sessionId, folder } = item as Record<string, unknown>
    if (typeof paneId !== 'string' || paneId === '' || paneId.length > 128) continue
    if (!inventoryAgent(agent)) continue
    if (typeof sessionId !== 'string' || typeof folder !== 'string') continue
    requests.push({ paneId, agent, sessionId, folder })
  }
  return requests
}

/** One pass over the watched sessions, one at a time and in the same order, so the inventory cache never cycles. */
export async function readTodoFeed(requests: readonly TodoFeedRequest[], read: ReadInventory = sessionInventory): Promise<Map<string, TodoProgress | null>> {
  const next = new Map<string, TodoProgress | null>()
  for (const { paneId, agent, sessionId, folder } of requests) {
    const result = await read({ agent, sessionId, folder }, { helpers: false, background: true })
    next.set(paneId, result.status === 'ok' ? todoProgress(result.inventory.plan, result.modifiedAt) : null)
  }
  return next
}

/** The window shows tabs and cards only while it is on screen (or minimized, where a finished list still deserves its notification). */
const isLive = (window: BrowserWindow): boolean => !window.isDestroyed() && (window.isVisible() || window.isMinimized())

export function installTodoFeed(main: BrowserWindow, read: ReadInventory = sessionInventory): () => void {
  let requests: TodoFeedRequest[] = []
  let known: Map<string, TodoProgress | null> = new Map()
  let busy = false
  let stopped = false
  const trusted = (event: IpcMainEvent): boolean => event.sender === main.webContents && event.senderFrame === main.webContents.mainFrame
  const tick = async (): Promise<void> => {
    if (busy || stopped || requests.length === 0 || !isLive(main)) return
    busy = true
    try {
      const next = await readTodoFeed(requests, read)
      if (stopped || main.isDestroyed()) return
      const changes: TodoChange[] = diffTodoFeed(known, next)
      known = next
      if (changes.length > 0) main.webContents.send(TODO_FEED_IPC.changes, changes)
    } catch (error) {
      console.warn('Could not read the to-do lists', error)
    } finally {
      busy = false
    }
  }
  const onWatch = (event: IpcMainEvent, raw: unknown): void => {
    if (!trusted(event)) return
    requests = validTodoRequests(raw)
    void tick()
  }
  // A page that loads again holds nothing: it asks again for what to watch and is then sent every list afresh.
  const onLoad = (): void => {
    requests = []
    known = new Map()
  }
  ipcMain.on(TODO_FEED_IPC.watch, onWatch)
  main.webContents.on('did-start-loading', onLoad)
  const timer = setInterval(() => void tick(), TODO_POLL_MS)
  return () => {
    stopped = true
    clearInterval(timer)
    ipcMain.removeListener(TODO_FEED_IPC.watch, onWatch)
    if (!main.isDestroyed()) main.webContents.removeListener('did-start-loading', onLoad)
  }
}
