/** Reads the sub-agents (helpers) a Claude session started, from <session>/subagents next to its log, tailing each transcript as it grows. */
import { readdir, readFile, stat } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { EMPTY_INVENTORY, type ChatInventory, type HelperEntry, type HelperNote } from '../shared/chatInventory'
import { buildHelper, createHelperParser, EMPTY_TRANSCRIPT, parseHelperMeta, sortHelpers, type HelperMeta } from '../shared/inventoryHelpers'
import { createInventoryParser } from '../shared/inventoryParse'
import { createSessionLogTail } from './sessionLogTail'
import { mapLimited } from './worktreeInspect'
import type { SubPulls } from './inventoryGit'
import { locateSession } from './transcriptExport'

/** The newest helpers kept per session. */
export const HELPERS_MAX = 40
const META_MAX_BYTES = 64 * 1024
const AGENT_META = /^agent-([\w-]{1,64})\.meta\.json$/
const LOG_TTL_MS = 10_000
/** Helper transcripts read at once; each read is also cut into chunks, so a busy session cannot spike memory. */
export const HELPER_READ_AT_ONCE = 4
const TRANSCRIPT_CHUNK_BYTES = 256 * 1024
/** Room for the helpers of about three sessions, so switching sessions does not evict the one you just left. */
export const HELPER_CACHE_LIMIT = HELPERS_MAX * 3

/** A helper's transcript is read like a session log. Its path travels in `folder`, since the tail only needs it to find the file. */
const transcriptTail = createSessionLogTail({
  lines: () => createHelperParser(),
  empty: EMPTY_TRANSCRIPT,
  cacheLimit: HELPER_CACHE_LIMIT,
  chunkBytes: TRANSCRIPT_CHUNK_BYTES,
  missTtlMs: 3000,
  locate: async (request) => ({ path: request.folder })
})

/** The same transcripts read as a session log, for the pull requests a helper opened. Kept apart from the helper parser so each stays small. */
const pullTail = createSessionLogTail<ChatInventory>({
  lines: createInventoryParser,
  empty: EMPTY_INVENTORY,
  cacheLimit: HELPERS_MAX,
  chunkBytes: TRANSCRIPT_CHUNK_BYTES,
  missTtlMs: 3000,
  locate: async (request) => ({ path: request.folder })
})

const finishedMeta = new Map<string, HelperMeta>()
const logPaths = new Map<string, { path: string | null; at: number }>()

async function sessionLogPath(sessionId: string, folder: string, now: number): Promise<string | null> {
  const known = logPaths.get(sessionId)
  if (known && (known.path !== null || now - known.at < LOG_TTL_MS)) return known.path
  const found = await locateSession({ agent: 'claude', sessionId, folder })
  logPaths.set(sessionId, { path: found?.path ?? null, at: now })
  return found?.path ?? null
}

async function readMeta(path: string): Promise<HelperMeta | null> {
  const cached = finishedMeta.get(path)
  if (cached) return cached
  try {
    if ((await stat(path)).size > META_MAX_BYTES) return null
    const meta = parseHelperMeta(await readFile(path, 'utf8'))
    if (meta?.finished) finishedMeta.set(path, meta)
    return meta
  } catch {
    return null
  }
}

export interface HelperAgent { id: string; meta: string; log: string; at: number }

async function newestAgents(dir: string): Promise<HelperAgent[]> {
  let names: string[]
  try {
    names = await readdir(dir)
  } catch {
    return []
  }
  const found = await Promise.all(
    names.flatMap((name) => {
      const id = AGENT_META.exec(name)?.[1]
      if (!id) return []
      const log = join(dir, `agent-${id}.jsonl`)
      return [stat(log).then((info) => ({ id, meta: join(dir, name), log, at: info.mtimeMs }), () => null)]
    })
  )
  return found.flatMap((entry) => (entry ? [entry] : [])).sort((a, b) => b.at - a.at).slice(0, HELPERS_MAX)
}

export interface HelpersRead {
  helpers: HelperEntry[]
  /** Moves whenever any helper's transcript or meta changed. */
  version: string
  /** The newest helper transcripts found, for reading their pull requests without listing the folder again. */
  agents: HelperAgent[]
}

/** The helpers of a Claude session, or none when it started none. `notes` is what the session's own log says about how they ended. */
export async function readHelpers(sessionId: string, folder: string, notes: readonly HelperNote[], now = Date.now()): Promise<HelpersRead> {
  const logPath = await sessionLogPath(sessionId, folder, now)
  if (!logPath) return { helpers: [], version: '', agents: [] }
  const agents = await newestAgents(join(dirname(logPath), sessionId, 'subagents'))
  const byId = new Map(notes.map((note) => [note.id, note]))
const read = await mapLimited(agents, HELPER_READ_AT_ONCE, async (agent) => {
    const [meta, transcript] = await Promise.all([readMeta(agent.meta), transcriptTail({ agent: 'claude', sessionId: `${sessionId}/${agent.id}`, folder: agent.log })])
    if (!meta || transcript.status !== 'ok') return null
      return { helper: buildHelper(agent.id, meta, transcript.value, byId.get(agent.id), now), version: `${agent.id}:${transcript.version}:${meta.finished}` }
  })
  const ok = read.flatMap((entry) => (entry ? [entry] : []))
  return { helpers: sortHelpers(ok.map((entry) => entry.helper)), version: ok.map((entry) => entry.version).join('|'), agents }
}

async function listAgents(sessionId: string, folder: string, now: number): Promise<HelperAgent[]> {
  const logPath = await sessionLogPath(sessionId, folder, now)
  return logPath ? newestAgents(join(dirname(logPath), sessionId, 'subagents')) : []
}

/** The pull requests the session's helpers opened or touched, from their transcripts (the newest HELPERS_MAX, tailed like the helpers list). */
export async function readHelperPulls(sessionId: string, folder: string, now = Date.now(), known?: readonly HelperAgent[]): Promise<SubPulls[]> {
  const agents = known ?? await listAgents(sessionId, folder, now)
  const read = await mapLimited(agents, HELPER_READ_AT_ONCE, (agent) => pullTail({ agent: 'claude', sessionId: `${sessionId}/${agent.id}`, folder: agent.log }))
  return read.flatMap((result) => (result.status === 'ok' ? [{ pulls: result.value.pulls, unresolvedPulls: result.value.unresolvedPulls }] : []))
}
