/** Serves the "In this chat" inventory of a Claude or Codex session, read from its log as it grows. */
import { ipcMain } from 'electron'
import { EMPTY_INVENTORY, INVENTORY_IPC, inventoryAgent, type ChatInventory, type InventoryRequest, type InventoryResult } from '../shared/chatInventory'
import { createInventoryParser } from '../shared/inventoryParse'
import { TODO_FEED_MAX } from '../shared/todoFeed'
import { createSessionLogTail } from './sessionLogTail'
import { locateSession } from './transcriptExport'

const SESSION_ID = /^[\w-]{1,128}$/
const FOLDER_MAX = 4096

const inventoryTail = createSessionLogTail<ChatInventory>({
  lines: createInventoryParser,
  empty: EMPTY_INVENTORY,
  // A new session writes its log with its first message; the tab should fill in within a poll or two of that.
  missTtlMs: 3000,
  // The Side panel, the Mini window and the to-do feed read the same sessions; the feed watches at most TODO_FEED_MAX of them, so it never pushes the panel's out.
  cacheLimit: TODO_FEED_MAX + 8,
  locate: (request) => locateSession({ agent: request.agent, sessionId: request.sessionId, folder: request.folder })
})

/** A request from the page, checked field by field: it names a log to read, so nothing loose gets through. */
function validRequest(raw: unknown): InventoryRequest | null {
  if (typeof raw !== 'object' || raw === null) return null
  const request = raw as Record<string, unknown>
  const { agent, sessionId, folder, version } = request
  if (agent !== 'claude' && agent !== 'codex' && agent !== 'gemini' && agent !== 'shell') return null
  if (typeof sessionId !== 'string' || !SESSION_ID.test(sessionId)) return null
  if (typeof folder !== 'string' || folder.length > FOLDER_MAX || folder.includes('\0')) return null
  if (version !== undefined && typeof version !== 'string') return null
  return { agent, sessionId, folder, ...(version === undefined ? {} : { version }) }
}

export async function sessionInventory(raw: unknown): Promise<InventoryResult> {
  const request = validRequest(raw)
  if (!request) return { status: 'no-session' }
  if (!inventoryAgent(request.agent)) return { status: 'unsupported' }
  const result = await inventoryTail({ agent: request.agent, sessionId: request.sessionId, folder: request.folder, version: request.version })
  if (result.status !== 'ok') return result
  return { status: 'ok', inventory: result.value, version: result.version, truncated: result.truncated, modifiedAt: result.modifiedAt }
}

export function registerInventoryIpc(): void {
  ipcMain.handle(INVENTORY_IPC.read, (_event, request: unknown) => sessionInventory(request))
}
