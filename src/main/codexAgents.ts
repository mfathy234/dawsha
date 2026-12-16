/**
 * Finds and follows the sub-agents of one Codex session. Only rollouts under the Codex home are read, only those
 * started after the parent, and of those only the head unless it names this session (or one of its agents) as parent.
 */
import { open, stat } from 'node:fs/promises'
import { basename, join } from 'node:path'
import {
  createCodexAgentTracker, createCodexChildParser, EMPTY_CODEX_CHILD, mergeCodexAgents, parseCodexChildMeta,
  type CodexAgent, type CodexAgentSignal, type CodexChildLog, type CodexChildMeta
} from '../shared/codexAgents'
import { EMPTY_INVENTORY, type ChatInventory } from '../shared/chatInventory'
import { rolloutIdFromName } from '../shared/codexSession'
import { createInventoryParser } from '../shared/inventoryParse'
import { codexHome } from './agentLaunch'
import type { SubPulls } from './inventoryGit'
import { listRolloutFilesShared } from './projectSessions'
import { createSessionLogTail } from './sessionLogTail'
import { mapLimited } from './worktreeInspect'

const AGENTS_MAX = 40
const READ_AT_ONCE = 4
const HEAD_CACHE_MAX = 2048
const FAMILY_SCAN_NEAR = 512
const FAMILY_SCAN_NEWEST = 512
const FAMILY_CACHE_MS = 1000
const FAMILY_CACHE_MAX = 64
const HEAD_STEP = 64 * 1024
/** A session_meta line carries the base instructions, so it can be long. */
const HEAD_MAX = 512 * 1024
const CHUNK_BYTES = 256 * 1024
/** "2026-12-16T10-00-00" in rollout-<that>-<id>.jsonl, which sorts by when the session started. */
const stampOf = (path: string): string => basename(path).slice('rollout-'.length, 'rollout-'.length + 19)

const tailOptions = { chunkBytes: CHUNK_BYTES, missTtlMs: 3000, locate: async (request: { folder: string }) => ({ path: request.folder }) }
const parentTail = createSessionLogTail<CodexAgentSignal[]>({ ...tailOptions, lines: createCodexAgentTracker, empty: [], cacheLimit: 12 })
const childTail = createSessionLogTail<CodexChildLog>({ ...tailOptions, lines: createCodexChildParser, empty: EMPTY_CODEX_CHILD, cacheLimit: AGENTS_MAX * 3 })
const pullTail = createSessionLogTail<ChatInventory>({ ...tailOptions, lines: createInventoryParser, empty: EMPTY_INVENTORY, cacheLimit: AGENTS_MAX })

/** The parent each rollout names, read once from its first line; null for a rollout that is not a spawned agent. */
const heads = new Map<string, CodexChildMeta | null>()
const families = new Map<string, { at: number; promise: Promise<Family | null> }>()

async function firstLine(path: string): Promise<string | null> {
  const handle = await open(path, 'r')
  try {
    let text = Buffer.alloc(0)
    while (text.length < HEAD_MAX) {
      const piece = Buffer.alloc(HEAD_STEP)
      const { bytesRead } = await handle.read(piece, 0, piece.length, text.length)
      if (bytesRead === 0) return null
      text = Buffer.concat([text, piece.subarray(0, bytesRead)])
      const end = text.indexOf(0x0a)
      if (end >= 0) return text.subarray(0, end).toString('utf8')
    }
    return ''
  } finally {
    await handle.close()
  }
}

async function headOf(path: string): Promise<CodexChildMeta | null> {
  const known = heads.get(path)
  if (known !== undefined) {
    heads.delete(path)
    heads.set(path, known)
    return known
  }
  try {
    const line = await firstLine(path)
    // A first line still being written is read again next time.
    if (line === null) return null
    const meta = parseCodexChildMeta(line)
    const owned = meta && meta.id === rolloutIdFromName(basename(path)) ? meta : null
    heads.set(path, owned)
    if (heads.size > HEAD_CACHE_MAX) heads.delete(heads.keys().next().value!)
    return owned
  } catch {
    return null
  }
}

interface Child {
  path: string
  meta: CodexChildMeta
  at: number
}

interface Family {
  parent: string
  children: Child[]
}

/** The parent's rollout and the newest rollouts of its agents, their agents included. */
async function findFamily(sessionId: string, now: number): Promise<Family | null> {
  const files = await listRolloutFilesShared(join(codexHome(), 'sessions'), now)
  const parent = files.find((file) => rolloutIdFromName(basename(file)) === sessionId)
  if (!parent) return null
  const since = stampOf(parent)
  const later = files.filter((file) => file !== parent && stampOf(file) >= since).sort((a, b) => stampOf(a).localeCompare(stampOf(b)))
  const candidates = later.length <= FAMILY_SCAN_NEAR + FAMILY_SCAN_NEWEST
    ? later
    : [...later.slice(0, FAMILY_SCAN_NEAR), ...later.slice(-FAMILY_SCAN_NEWEST)]
  const metas = await mapLimited(candidates, READ_AT_ONCE, async (path) => ({ path, meta: await headOf(path) }))
  const family = new Set([sessionId])
  let found: { path: string; meta: CodexChildMeta }[] = []
  // Repeated because two agents started within one second can sort child before parent.
  for (let grew = true; grew; ) {
    grew = false
    for (const { path, meta } of metas) {
      if (!meta || family.has(meta.id) || !family.has(meta.parentId)) continue
      family.add(meta.id)
      found = [...found, { path, meta }]
      grew = true
    }
  }
  const dated = await Promise.all(found.map((child) => stat(child.path).then((info) => ({ ...child, at: info.mtimeMs }), () => null)))
  return { parent, children: dated.flatMap((child) => (child ? [child] : [])).sort((a, b) => b.at - a.at).slice(0, AGENTS_MAX) }
}

async function familyOf(sessionId: string, now: number): Promise<Family | null> {
  const key = `${join(codexHome(), 'sessions')}\0${sessionId}`
  const known = families.get(key)
  if (known && now >= known.at && now - known.at < FAMILY_CACHE_MS) return known.promise
  const promise = findFamily(sessionId, now)
  const entry = { at: now, promise }
  families.delete(key)
  families.set(key, entry)
  if (families.size > FAMILY_CACHE_MAX) families.delete(families.keys().next().value!)
  void promise.catch(() => { if (families.get(key) === entry) families.delete(key) })
  return promise
}

/** The sub-agents of a Codex session, or none when it started none. */
export async function readCodexAgents(sessionId: string, now = Date.now()): Promise<CodexAgent[]> {
  const family = await familyOf(sessionId, now)
  if (!family) return []
  const signals = await parentTail({ agent: 'codex', sessionId, folder: family.parent })
  const children = await mapLimited(family.children, READ_AT_ONCE, async (child) => {
    const log = await childTail({ agent: 'codex', sessionId: child.meta.id, folder: child.path })
    return log.status === 'ok' ? { meta: child.meta, log: log.value } : null
  })
  return mergeCodexAgents(signals.status === 'ok' ? signals.value : [], children.flatMap((child) => (child ? [child] : [])), now)
}

/** The pull requests the session's agents opened or touched, from their own rollouts. */
export async function readCodexAgentPulls(sessionId: string, now = Date.now()): Promise<SubPulls[]> {
  const family = await familyOf(sessionId, now)
  if (!family) return []
  const read = await mapLimited(family.children, READ_AT_ONCE, (child) => pullTail({ agent: 'codex', sessionId: child.meta.id, folder: child.path }))
  return read.flatMap((result) => (result.status === 'ok' ? [{ pulls: result.value.pulls, unresolvedPulls: result.value.unresolvedPulls }] : []))
}
