import { open, readFile, readdir, stat } from 'node:fs/promises'
import { join } from 'node:path'
import { codexHome } from './agentLaunch'
import {
  codexInfoFromTail,
  codexStatusFromMarker,
  lastTurnMarker,
  parseRolloutMeta,
  parseSessionIndex,
  rolloutIdFromName,
  type RolloutMeta
} from '../shared/codexSession'
import type { CodexSession } from '../shared/types'
import { codexDetail } from '../shared/sessionDetail'
import { startPollLoop, type PollLoop } from './watchBackoff'

const POLL_MS = 3000
const RECENT_MS = 3 * 24 * 60 * 60 * 1000
const META_BYTES = 512 * 1024
const TAIL_BYTES = 256 * 1024

const metaCache = new Map<string, RolloutMeta | null>()
interface PromptEntry { prompt: string | null; scanned: number }
const promptCache = new Map<string, PromptEntry>()

export function clearCodexCaches(): void {
  metaCache.clear()
  promptCache.clear()
  tailCache.clear()
}

export async function readRange(path: string, start: number, length: number): Promise<string> {
  const handle = await open(path, 'r')
  try {
    const buffer = Buffer.alloc(length)
    const { bytesRead } = await handle.read(buffer, 0, length, start)
    return buffer.subarray(0, bytesRead).toString('utf8')
  } finally {
    await handle.close()
  }
}

/** Reads a rollout's head once; a rollout with no prompt yet is only read again after its scanned part grew. */
export async function readMeta(path: string, size: number, read: typeof readRange = readRange): Promise<RolloutMeta | null> {
  const scanned = Math.min(size, META_BYTES)
  const known = promptCache.get(path)
  if (metaCache.has(path) && known && (known.prompt || known.scanned >= scanned)) return metaCache.get(path) ?? null
  const head = await read(path, 0, scanned)
  promptCache.set(path, { prompt: codexDetail(head, 1, true).firstPrompt || null, scanned })
  const newline = head.indexOf('\n')
  const complete = newline >= 0 || size > META_BYTES
  const meta = newline < 0 && complete ? null : parseRolloutMeta(newline < 0 ? head : head.slice(0, newline))
  if (meta || complete) metaCache.set(path, meta)
  return meta
}

export async function listRollouts(root: string): Promise<string[]> {
  const files: string[] = []
  const walk = async (dir: string, depth: number): Promise<void> => {
    let entries
    try {
      entries = await readdir(dir, { withFileTypes: true })
    } catch {
      return
    }
    for (const entry of entries) {
      const path = join(dir, entry.name)
      if (entry.isDirectory() && depth < 3) await walk(path, depth + 1)
      else if (entry.isFile() && rolloutIdFromName(entry.name)) files.push(path)
    }
  }
  await walk(root, 0)
  return files
}

async function readNames(home: string): Promise<Map<string, string>> {
  try {
    return parseSessionIndex(await readFile(join(home, 'session_index.jsonl'), 'utf8'))
  } catch {
    return new Map()
  }
}

interface TailFacts { size: number; mtimeMs: number; marker: string | null; info: ReturnType<typeof codexInfoFromTail> }
const tailCache = new Map<string, TailFacts>()

/** What a rollout's tail says, read and parsed again only when the file changed (a 256 KB read per rollout every 3 seconds adds up). */
async function tailFacts(path: string, size: number, mtimeMs: number): Promise<TailFacts> {
  const known = tailCache.get(path)
  if (known && known.size === size && known.mtimeMs === mtimeMs) return known
  const tail = await readRange(path, Math.max(0, size - TAIL_BYTES), TAIL_BYTES)
  const facts = { size, mtimeMs, marker: lastTurnMarker(tail), info: codexInfoFromTail(tail) }
  tailCache.set(path, facts)
  return facts
}

async function readOne(path: string, names: Map<string, string>, now: number): Promise<CodexSession | null> {
  try {
    const info = await stat(path)
    if (now - info.mtimeMs > RECENT_MS) return null
    const meta = await readMeta(path, info.size)
    if (!meta) return null
    const tail = await tailFacts(path, info.size, info.mtimeMs)
    return {
      sessionId: meta.sessionId,
      cwd: meta.cwd,
      name: names.get(meta.sessionId),
      firstPrompt: promptCache.get(path)?.prompt ?? undefined,
      nameSource: names.has(meta.sessionId) ? 'ai' : 'prompt',
      startedAt: meta.startedAt,
      headless: meta.headless || undefined,
      updatedAt: Math.round(info.mtimeMs),
      status: codexStatusFromMarker(tail.marker, info.mtimeMs, now),
      ...tail.info
    }
  } catch {
    return null
  }
}

export async function readCodexSessions(home: string = codexHome()): Promise<CodexSession[]> {
  const [files, names] = await Promise.all([listRollouts(join(home, 'sessions')), readNames(home)])
  const now = Date.now()
  const sessions = await Promise.all(files.map((file) => readOne(file, names, now)))
  const listed = new Set(files)
  for (const path of tailCache.keys()) if (!listed.has(path)) tailCache.delete(path)
  return sessions.filter((s): s is CodexSession => s !== null)
}

export class CodexWatcher {
  private loop: PollLoop | null = null
  private last = ''

  constructor(private readonly onChange: (sessions: CodexSession[]) => void) {}

  start(): void {
    this.loop?.stop()
    this.loop = startPollLoop(() => this.tick(), POLL_MS)
  }

  stop(): void {
    this.loop?.stop()
    this.loop = null
  }

  private async tick(): Promise<void> {
    const sessions = await readCodexSessions()
    const signature = JSON.stringify(sessions.map((s) => [s.sessionId, s.cwd, s.name, s.firstPrompt, s.status, s.startedAt, s.model, s.contextPercent, s.updatedAt]))
    if (signature === this.last) return
    this.last = signature
    this.onChange(sessions)
  }
}
