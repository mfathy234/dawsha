import type { BackgroundTask } from '../../shared/chatBackground'
import { baseName, fileUrlToPath, type ChatImageRef } from '../../shared/chatImage'
import { CHAT_TARGET_MAX, type ChatItem } from '../../shared/chatLog'
import { lineCount, parsePatch } from '../../shared/timelineParse'
import { asTime, flat, isRecord, type Json } from '../../shared/transcript'
import { CHAT_TEXT } from '../../shared/chatStrings'
import { codexBackgroundTasks, createCodexAgentTracker, mergeCodexAgents } from '../../shared/codexAgents'
import { ChatBuilder } from './builder'
import { ImageCollector, type ImageEntry } from './imageTable'
import type { ChatLineReader, ReaderStats } from './reader'
import { shellShape, type ToolShape } from './toolShape'

const KNOWN = new Set(['session_meta', 'event_msg', 'response_item', 'turn_context'])
const WRAPPER = /^(?:bash|sh|zsh|pwsh|powershell|cmd)(?:\.exe)?$/i
const LIMIT_TEXT = /usage limit|rate limit|hit your limit/i
const UNMATCHED_MAX = 6
const str = (value: unknown): string => (typeof value === 'string' ? value : '')

type MessageSource = 'event' | 'item'

function itemText(content: unknown): string {
  if (!Array.isArray(content)) return ''
  return content.map((part) => (isRecord(part) ? str(part.text) : '')).join('')
}

/** The readable text of a Reasoning item: its summary parts, or its content when there is no summary. Empty when it holds none. */
function reasoningText(item: Json): string {
  const parts = (value: unknown): string[] =>
    Array.isArray(value) ? value.map((part) => (typeof part === 'string' ? part : isRecord(part) ? str(part.text) : '')).filter((text) => text.trim() !== '') : []
  const summary = parts(item.summary)
  return (summary.length > 0 ? summary : parts(item.content)).join('\n\n')
}

function commandOf(item: Json): string {
  const command = item.command
  if (Array.isArray(command)) {
    const parts = command.map(String)
    const wrapped = parts.length >= 3 && WRAPPER.test(parts[0].split(/[\\/]/).pop() ?? '') && parts[1].startsWith('-')
    return wrapped ? parts[parts.length - 1] : parts.join(' ')
  }
  return str(command)
}

function changeShape(path: string, change: Json): ToolShape {
  const kind = str(change.type)
  const diff = str(change.unified_diff)
  const content = str(change.content)
  if (diff !== '') {
    const lines = diff.split('\n')
    return {
      kind: 'edit',
      verb: 'Edited',
      target: path,
      added: lines.filter((line) => line.startsWith('+') && !line.startsWith('+++')).length,
      removed: lines.filter((line) => line.startsWith('-') && !line.startsWith('---')).length,
      preview: diff
    }
  }
  const mark = kind === 'delete' ? '-' : '+'
  const body = content.replace(/\n$/, '')
  const count = lineCount(content)
  return {
    kind: kind === 'delete' ? 'edit' : 'create',
    verb: kind === 'delete' ? 'Deleted' : 'Created',
    target: path,
    added: kind === 'delete' ? 0 : count,
    removed: kind === 'delete' ? count : 0,
    preview: body === '' ? '' : body.split('\n').map((line) => `${mark}${line}`).join('\n')
  }
}

/** Reads a Codex rollout: finished items arrive as event_msg item_completed records, the user and agent messages among them. */
export class CodexChatReader implements ChatLineReader {
  constructor(private readonly folder?: string) {}

  private readonly builder = new ChatBuilder()
  private readonly collector = new ImageCollector()
  /** Pictures of a user message that arrived before the message's own record. */
  private held: ChatImageRef[] = []
  private lines = 0
  private known = 0
  private counter = 0
  private limitHit = false
  private readonly agents = createCodexAgentTracker()
  private unmatched: Record<MessageSource, string[]> = { event: [], item: [] }

  get stats(): ReaderStats {
    return { lines: this.lines, known: this.known }
  }

  get earlier(): number {
    return this.builder.earlier
  }

  items(): ChatItem[] {
    return this.builder.items()
  }

  /** The agents this session spawned, as far as its own log says; the chat service adds what their rollouts say. */
  background(): BackgroundTask[] {
    return codexBackgroundTasks(mergeCodexAgents(this.agents.snapshot(), [], Date.now()))
  }

  image(id: string): ImageEntry | undefined {
    return this.collector.get(id)
  }

  feed(text: string): void {
    for (const line of text.split('\n')) {
      if (!line.startsWith('{')) continue
      let record: unknown
      try {
        record = JSON.parse(line)
      } catch {
        continue
      }
      if (isRecord(record)) this.record(record)
    }
  }

  private nextId(prefix: string, id?: unknown): string {
    this.counter += 1
    return typeof id === 'string' && id !== '' ? id : `${prefix}${this.counter}`
  }

  private record(record: Json): void {
    this.lines += 1
    if (typeof record.type === 'string' && KNOWN.has(record.type)) this.known += 1
    this.agents.record(record)
    if (record.type === 'response_item' && isRecord(record.payload)) return this.responseItem(record.payload)
    if (record.type !== 'event_msg' || !isRecord(record.payload)) return
    const payload = record.payload
    const at = asTime(record.timestamp)
    const kind = payload.type
    if (kind === 'item_completed' && isRecord(payload.item)) this.item(payload.item, at)
    else if (kind === 'user_message') this.say('event', this.nextId('u'), 'user', str(payload.message), at)
    else if (kind === 'agent_message') this.say('event', this.nextId('a'), 'agent', str(payload.message), at)
    else if (kind === 'turn_aborted') this.builder.notice(this.nextId('x'), 'interrupted', CHAT_TEXT.interrupted, at)
    else if (kind === 'error') this.failure(str(payload.message), at)
    else if (kind === 'token_count') this.limits(payload, at)
  }

  /** One message can arrive as an event and as an item. The second is its twin and is skipped; a message said twice, one after the other, is kept. */
  private say(source: MessageSource, id: string, role: 'user' | 'agent', text: string, at: number | undefined): void {
    const key = `${role}\n${text.trim()}`
    const other = source === 'event' ? 'item' : 'event'
    const twin = this.unmatched[other].indexOf(key)
    if (twin >= 0) {
      this.unmatched[other] = this.unmatched[other].filter((_, index) => index !== twin)
      this.settleHeld()
      return
    }
    this.unmatched[source] = [...this.unmatched[source], key].slice(-UNMATCHED_MAX)
    const images = role === 'user' ? this.held : []
    if (role === 'user') this.held = []
    this.builder.message(id, role, text, at, images)
  }

  private item(item: Json, at: number | undefined): void {
    const id = this.nextId('i', item.id)
    if (item.type === 'UserMessage') this.say('item', id, 'user', itemText(item.content), at)
    else if (item.type === 'AgentMessage') this.say('item', id, 'agent', itemText(item.content), at)
    else if (item.type === 'CommandExecution') this.command(id, item, at)
    else if (item.type === 'FileChange') this.fileChange(id, item, at)
    else if (item.type === 'McpToolCall') this.mcp(id, item, at)
    else if (item.type === 'Reasoning') this.builder.thought(id, reasoningText(item), at)
    else if (item.type === 'ImageView') this.imageView(id, item, at)
    else if (item.type === 'Extension') this.generated(id, item, at)
  }

  /** The agent looked at a picture file. */
  private imageView(id: string, item: Json, at: number | undefined): void {
    const path = fileUrlToPath(str(item.path))
    const ref = path ? this.collector.fromFile(path) : null
    if (!path || !ref) return
    this.builder.call(id, { kind: 'read', verb: 'Viewed', target: flat(path, CHAT_TARGET_MAX), preview: '', images: [ref] }, at)
    this.builder.result(id, { output: '' })
  }

  /** A picture the agent made. Its inline copy is huge and skipped; the saved file is what is shown. */
  private generated(id: string, item: Json, at: number | undefined): void {
    const saved = str(item.savedPath)
    const ref = saved === '' ? null : this.collector.fromFile(saved)
    if (!ref || !str(item.kind).startsWith('image')) return
    this.builder.call(id, { kind: 'other', verb: 'Generated', target: baseName(saved), preview: '', images: [ref] }, at)
    this.builder.result(id, { output: '', failed: item.status === 'failed' })
  }

  /** User messages with pictures carry them as input_image parts here, not in the event that holds the typed text. */
  private responseItem(payload: Json): void {
    if (payload.type !== 'message' || payload.role !== 'user' || !Array.isArray(payload.content)) return
    const images = payload.content.flatMap((part) => {
      const ref = isRecord(part) && part.type === 'input_image' ? this.collector.fromDataUrl(str(part.image_url)) : null
      return ref ? [ref] : []
    })
    if (images.length === 0) return
    this.held = [...this.held, ...images]
    this.settleHeld()
  }

  /** Pictures wait for their message; if it is already there they join it. */
  private settleHeld(): void {
    if (this.held.length > 0 && this.builder.attachToLastUser(this.held)) this.held = []
  }

  private command(id: string, item: Json, at: number | undefined): void {
    const command = commandOf(item)
    this.builder.call(id, shellShape(command, undefined, this.folder), at)
    const code = typeof item.exit_code === 'number' ? item.exit_code : 0
    this.builder.result(id, { output: str(item.aggregated_output), failed: item.status === 'failed' || code !== 0 })
  }

  private fileChange(id: string, item: Json, at: number | undefined): void {
    const changes = isRecord(item.changes) ? Object.entries(item.changes) : []
    changes.forEach(([path, change], index) => {
      if (!isRecord(change)) return
      const key = `${id}#${index}`
      this.builder.call(key, changeShape(path, change), at)
      this.builder.result(key, { output: '', failed: item.status === 'failed' })
    })
    if (changes.length > 0 || str(item.patch) === '') return
    for (const part of parsePatch(str(item.patch))) {
      const key = `${id}:${part.path}`
      this.builder.call(key, { kind: 'edit', verb: 'Edited', target: part.path, added: part.added, removed: part.removed, preview: '' }, at)
      this.builder.result(key, { output: '' })
    }
  }

  private mcp(id: string, item: Json, at: number | undefined): void {
    const args = isRecord(item.arguments) ? item.arguments : {}
    const title = str(args.title) || `${str(item.server)}.${str(item.tool)}`
    this.builder.call(id, { kind: 'mcp', verb: 'Used', target: flat(title, CHAT_TARGET_MAX), preview: '' }, at)
    const result = isRecord(item.result) ? item.result : {}
    this.builder.result(id, { output: itemText(result.content), failed: result.isError === true || item.status === 'failed' })
  }

  private failure(message: string, at: number | undefined): void {
    if (message.trim() === '') return
    this.builder.notice(this.nextId(LIMIT_TEXT.test(message) ? 'l' : 'e'), LIMIT_TEXT.test(message) ? 'limit' : 'error', message, at)
  }

  private limits(payload: Json, at: number | undefined): void {
    const rates = isRecord(payload.rate_limits) ? payload.rate_limits : {}
    const windows = [rates.primary, rates.secondary].filter(isRecord)
    const full = windows.find((window) => typeof window.used_percent === 'number' && window.used_percent >= 100)
    if (full && !this.limitHit) {
      const resets = typeof full.resets_at === 'number' ? full.resets_at * 1000 : undefined
      this.builder.notice(this.nextId('l'), 'limit', CHAT_TEXT.codexLimit, at, resets)
    }
    this.limitHit = full !== undefined
  }
}
