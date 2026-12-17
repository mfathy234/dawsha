/** Serves the "In this chat" inventory of a Claude or Codex session, read from its log as it grows. */
import { ipcMain } from 'electron'
import { EMPTY_INVENTORY, INVENTORY_IPC, inventoryAgent, type ChatInventory, type InventoryRequest, type InventoryResult } from '../shared/chatInventory'
import { codexHelpers } from '../shared/codexAgents'
import { createInventoryParser } from '../shared/inventoryParse'
import { readCodexAgentPulls, readCodexAgents } from './codexAgents'
import { mergeGitChanges } from '../shared/inventoryReduce'
import { TODO_FEED_MAX } from '../shared/todoFeed'
import { readHelperPulls, readHelpers } from './helperInventory'
import { gitChanges, resolveInventoryPulls } from './inventoryGit'
import { createSessionLogTail } from './sessionLogTail'
import { locateSession } from './transcriptExport'

/** How long a background feed remembers that a session has no log, so it does not walk the log folders every poll. */
export const BACKGROUND_MISS_MS = 30_000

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
  if (agent !== 'claude' && agent !== 'codex' && agent !== 'agy' && agent !== 'shell') return null
  if (typeof sessionId !== 'string' || !SESSION_ID.test(sessionId)) return null
  if (typeof folder !== 'string' || folder.length > FOLDER_MAX || folder.includes('\0')) return null
  if (version !== undefined && typeof version !== 'string') return null
  return { agent, sessionId, folder, ...(version === undefined ? {} : { version }) }
}

export interface InventoryOptions {
  /** Read the session's helper transcripts too. Only the In this chat tab shows them; the to-do feeds poll many sessions and skip them. */
  helpers: boolean
  /** A feed that polls in the background (to-do feed, Mini window): a log that is not there yet is looked for again only every BACKGROUND_MISS_MS. */
  background?: boolean
}

export async function sessionInventory(raw: unknown, options: InventoryOptions = { helpers: false }): Promise<InventoryResult> {
  const request = validRequest(raw)
  if (!request) return { status: 'no-session' }
  if (!inventoryAgent(request.agent)) return { status: 'unsupported' }
  // The helpers' transcripts grow without the session's log changing, so the version covers both and the log is always read (it is cached).
  const result = await inventoryTail({ agent: request.agent, sessionId: request.sessionId, folder: request.folder }, options.background ? { missTtlMs: BACKGROUND_MISS_MS } : undefined)
  if (result.status !== 'ok') return result
  const helpers = options.helpers && request.agent === 'claude' ? await readHelpers(request.sessionId, request.folder, result.value.helperNotes) : { helpers: [], version: '', agents: [] }
  const shown = options.helpers && request.agent === 'codex' ? codexHelpers(await readCodexAgents(request.sessionId)) : helpers.helpers
  // Files a script or a generator changed never show in the log; git sees them. Only the tab asks, never the background feeds.
  const git = options.helpers ? await gitChanges(result.value.activity, result.value.files) : { changes: [], signature: '' }
  const helperPulls = !options.helpers ? [] : request.agent === 'claude' ? await readHelperPulls(request.sessionId, request.folder, Date.now(), helpers.agents) : await readCodexAgentPulls(request.sessionId)
  const pulls = await resolveInventoryPulls(result.value, Date.now(), helperPulls)
  // Codex agents have no transcript version of their own, so what the card shows of them stands in for one.
  const seen = request.agent === 'codex' ? JSON.stringify(shown) : `${helpers.version}|${shown.map((helper) => helper.status).join('')}`
  const version = `${result.version}|${seen}|${git.signature}|${JSON.stringify(pulls)}`
  if (request.version !== undefined && request.version === version) return { status: 'unchanged' }
  const files = mergeGitChanges(result.value.files, git.changes, result.modifiedAt)
  return { status: 'ok', inventory: { ...result.value, unresolvedPulls: undefined, files, pulls, helpers: shown }, version, truncated: result.truncated, modifiedAt: result.modifiedAt }
}

export function registerInventoryIpc(): void {
  ipcMain.handle(INVENTORY_IPC.read, (_event, request: unknown) => sessionInventory(request, { helpers: true }))
}
