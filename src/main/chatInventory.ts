/** Serves the "In this chat" inventory of a Claude or Codex session, read from its log as it grows. */
import { ipcMain } from 'electron'
import { EMPTY_INVENTORY, INVENTORY_IPC, inventoryAgent, type ChatInventory, type InventoryRequest, type InventoryResult } from '../shared/chatInventory'
import { createInventoryParser } from '../shared/inventoryParse'
import { readHelpers } from './helperInventory'
import { createSessionLogTail } from './sessionLogTail'
import { locateSession } from './transcriptExport'

const SESSION_ID = /^[\w-]{1,128}$/
const FOLDER_MAX = 4096

const inventoryTail = createSessionLogTail<ChatInventory>({
  lines: createInventoryParser,
  empty: EMPTY_INVENTORY,
  // A new session writes its log with its first message; the tab should fill in within a poll or two of that.
  missTtlMs: 3000,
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
  // The helpers' transcripts grow without the session's log changing, so the version covers both and the log is always read (it is cached).
  const result = await inventoryTail({ agent: request.agent, sessionId: request.sessionId, folder: request.folder })
  if (result.status !== 'ok') return result
  const helpers = request.agent === 'claude' ? await readHelpers(request.sessionId, request.folder, result.value.helperNotes) : { helpers: [], version: '' }
  const version = `${result.version}|${helpers.version}|${helpers.helpers.map((helper) => helper.status).join('')}`
  if (request.version !== undefined && request.version === version) return { status: 'unchanged' }
  return { status: 'ok', inventory: { ...result.value, helpers: helpers.helpers }, version, truncated: result.truncated }
}

export function registerInventoryIpc(): void {
  ipcMain.handle(INVENTORY_IPC.read, (_event, request: unknown) => sessionInventory(request))
}
