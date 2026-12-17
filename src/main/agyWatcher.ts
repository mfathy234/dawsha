import { readFile, stat } from 'node:fs/promises'
import { join } from 'node:path'
import { agyTail, agyUserText, parseAgyHistory } from '../shared/agySession'
import type { CodexSession } from '../shared/types'
import { agyHome } from './agyInstall'
import { readRange } from './codexWatcher'
import { startPollLoop, type PollLoop } from './watchBackoff'

const POLL_MS = 3000
const RECENT_MS = 3 * 24 * 60 * 60 * 1000
const HISTORY_BYTES = 1024 * 1024
const HEAD_BYTES = 256 * 1024
const TAIL_BYTES = 256 * 1024
const NAME_MAX = 80

/** An agy conversation is shaped like a Codex session: an id, a folder, a start, a status and a model. */
export type AgySession = CodexSession

export const agyTranscript = (id: string): string => join(agyHome(), 'brain', id, '.system_generated', 'logs', 'transcript.jsonl')

interface Head { startedAt?: number; headless: boolean; prompt?: string }
const headCache = new Map<string, Head>()
interface Facts { size: number; mtimeMs: number; value: ReturnType<typeof agyTail> }
const tailCache = new Map<string, Facts>()

export function clearAgyCaches(): void {
  headCache.clear()
  tailCache.clear()
}

async function readHistory(): Promise<ReturnType<typeof parseAgyHistory>> {
  try {
    const path = join(agyHome(), 'history.jsonl')
    const info = await stat(path)
    const text = info.size > HISTORY_BYTES ? await readRange(path, info.size - HISTORY_BYTES, HISTORY_BYTES) : await readFile(path, 'utf8')
    return parseAgyHistory(text)
  } catch {
    return []
  }
}

async function readOne(entry: ReturnType<typeof parseAgyHistory>[number], now: number): Promise<AgySession | null> {
  const path = agyTranscript(entry.conversationId)
  try {
    const info = await stat(path)
    if (now - info.mtimeMs > RECENT_MS) return null
    let tail = tailCache.get(path)
    if (!tail || tail.size !== info.size || tail.mtimeMs !== info.mtimeMs) {
      const text = await readRange(path, Math.max(0, info.size - TAIL_BYTES), TAIL_BYTES)
      const whole = info.size <= TAIL_BYTES ? text : text.slice(text.indexOf('\n') + 1)
      tail = { size: info.size, mtimeMs: info.mtimeMs, value: agyTail(whole, info.mtimeMs, now) }
      tailCache.set(path, tail)
    }
    let head = headCache.get(path)
    if (!head) {
      const text = await readRange(path, 0, Math.min(info.size, HEAD_BYTES))
      const parsed = agyTail(text.slice(0, text.lastIndexOf('\n') + 1) || text, info.mtimeMs, now)
      const user = text.split('\n').find((line) => line.includes('"USER_INPUT"'))
      let prompt: string | undefined
      try {
        prompt = user ? agyUserText((JSON.parse(user) as { content?: unknown }).content) || undefined : undefined
      } catch {
        prompt = undefined
      }
      head = { startedAt: parsed.startedAt, headless: parsed.headless, prompt }
      headCache.set(path, head)
    }
    const firstPrompt = head.prompt ?? entry.display
    return {
      sessionId: entry.conversationId,
      cwd: entry.workspace,
      name: firstPrompt ? firstPrompt.replace(/\s+/g, ' ').slice(0, NAME_MAX) : undefined,
      nameSource: 'prompt',
      firstPrompt: firstPrompt || undefined,
      startedAt: head.startedAt ?? Math.round(info.birthtimeMs),
      updatedAt: Math.round(info.mtimeMs),
      status: tail.value.status,
      model: tail.value.model,
      headless: head.headless || undefined
    }
  } catch {
    return null
  }
}

/** The Antigravity conversations of the last days, from history.jsonl and each one's transcript. Read-only. */
export async function readAgySessions(): Promise<AgySession[]> {
  const entries = await readHistory()
  const now = Date.now()
  const sessions = await Promise.all(entries.slice(-200).map((entry) => readOne(entry, now)))
  return sessions.filter((session): session is AgySession => session !== null)
}

export class AgyWatcher {
  private loop: PollLoop | null = null
  private last = ''

  constructor(private readonly onChange: (sessions: AgySession[]) => void) {}

  start(): void {
    this.loop?.stop()
    this.loop = startPollLoop(() => this.tick(), POLL_MS)
  }

  stop(): void {
    this.loop?.stop()
    this.loop = null
  }

  private async tick(): Promise<void> {
    const sessions = await readAgySessions()
    const signature = JSON.stringify(sessions.map((s) => [s.sessionId, s.cwd, s.name, s.status, s.startedAt, s.model, s.updatedAt]))
    if (signature === this.last) return
    this.last = signature
    this.onChange(sessions)
  }
}
