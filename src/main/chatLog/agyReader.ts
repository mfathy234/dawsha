import type { BackgroundTask } from '../../shared/chatBackground'
import { parseTodos, todoSummary } from '../../shared/chatCards'
import { CHAT_TARGET_MAX, type ChatItem } from '../../shared/chatLog'
import { CHAT_TEXT } from '../../shared/chatStrings'
import { AGY_KNOWN_TYPES, AGY_QUOTA, agyResetMs, agyToolArg, agyToolCalls, agyUserText, type AgyToolCall } from '../../shared/agySession'
import { asTime, flat, isRecord, type Json } from '../../shared/transcript'
import { ChatBuilder } from './builder'
import type { ImageEntry } from './imageTable'
import type { ChatLineReader, ReaderStats } from './reader'
import { lineOf, shellShape, type ToolShape } from './toolShape'

const str = (value: unknown): string => (typeof value === 'string' ? value : '')
const HEADER = /^(?:Created At:[^\n]*\n|Completed At:[^\n]*\n)+/
const RETRY = /\(attempt \d+\)/
const FAILED_RUN = /^(?:Command failed|Encountered error)/m
const EDIT_NAME = /edit|replace|patch|write|create/i

/** The tool's own printout, without the two timestamp lines every output starts with. */
const outputOf = (content: unknown): string => str(content).replace(HEADER, '').trim()

function planShape(args: Json): ToolShape {
  const steps = Array.isArray(args.steps) ? args.steps : []
  const todos = parseTodos({ todos: steps.filter(isRecord).map((step) => ({ content: str(step.title), status: str(step.status) })) })
  return { kind: 'todo', verb: 'Todos', target: todos.length > 0 ? todoSummary(todos) : '', preview: '', todos }
}

function shapeOf(call: AgyToolCall, folder: string | undefined): ToolShape {
  const { name, args } = call
  const path = str(args.Path) || str(args.AbsolutePath) || str(args.TargetFile) || str(args.File)
  if (name === 'run_command') return shellShape(str(args.CommandLine), str(args.toolSummary) || undefined, folder)
  if (name === 'update_steps') return planShape(args)
  if (name === 'invoke_subagent') return { kind: 'agent', verb: 'Agent', target: flat(str(args.Role) || str(args.TypeName) || str(args.Prompt), CHAT_TARGET_MAX), preview: '' }
  if (name === 'read_file' && path !== '') return { kind: 'read', verb: 'Read', target: flat(path, CHAT_TARGET_MAX), preview: '', path, ...lineOf(args.StartLine) }
  if (EDIT_NAME.test(name) && path !== '') {
    const content = str(args.Content) || str(args.ReplacementContent) || str(args.CodeContent)
    const created = /write|create/i.test(name)
    const preview = content === '' ? '' : content.replace(/\n$/, '').split('\n').map((line) => `+${line}`).join('\n')
    return { kind: created ? 'create' : 'edit', verb: created ? 'Created' : 'Edited', target: flat(path, CHAT_TARGET_MAX), path, added: content === '' ? 0 : content.split('\n').length, removed: 0, preview }
  }
  return { kind: 'other', verb: flat(name.replace(/_/g, ' '), 60), target: agyToolArg(call).slice(0, CHAT_TARGET_MAX), preview: '' }
}

/** Reads an Antigravity transcript.jsonl: one step per line; a planner step carries the answer and its tool calls, and the next steps carry their outputs in order. */
export class AgyChatReader implements ChatLineReader {
  constructor(private readonly folder?: string) {}

  private readonly builder = new ChatBuilder()
  private lines = 0
  private known = 0
  /** Ids of tool calls whose output has not arrived, in the order the outputs come. */
  private waiting: string[] = []

  get stats(): ReaderStats {
    return { lines: this.lines, known: this.known }
  }

  get earlier(): number {
    return this.builder.earlier
  }

  items(): ChatItem[] {
    return this.builder.items()
  }

  background(): BackgroundTask[] {
    return []
  }

  image(_id: string): ImageEntry | undefined {
    return undefined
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

  private record(record: Json): void {
    this.lines += 1
    const type = str(record.type)
    if (AGY_KNOWN_TYPES.has(type)) this.known += 1
    const step = typeof record.step_index === 'number' ? record.step_index : this.lines
    const at = asTime(record.created_at)
    if (type === 'USER_INPUT' && record.source === 'USER_EXPLICIT') this.builder.message(`u${step}`, 'user', agyUserText(record.content), at)
    else if (type === 'PLANNER_RESPONSE') this.planner(step, record, at)
    else if (type === 'GENERIC') this.output(record)
    else if (type === 'ERROR_MESSAGE') this.failure(step, str(record.error), at)
  }

  private planner(step: number, record: Json, at: number | undefined): void {
    this.builder.thought(`t${step}`, str(record.thinking), at)
    this.builder.message(`a${step}`, 'agent', str(record.content), at)
    agyToolCalls(record).forEach((call, index) => {
      const id = `c${step}.${index}`
      this.builder.call(id, shapeOf(call, this.folder), at)
      this.waiting = [...this.waiting, id]
    })
  }

  private output(record: Json): void {
    const id = this.waiting[0]
    if (id === undefined) return
    this.waiting = this.waiting.slice(1)
    const text = outputOf(record.content)
    this.builder.result(id, { output: text, failed: record.status === 'ERROR' || FAILED_RUN.test(text) })
  }

  /** Retried transport errors are noise; a quota error is a limit and says when it resets. */
  private failure(step: number, message: string, at: number | undefined): void {
    if (message.trim() === '') return
    if (AGY_QUOTA.test(message)) {
      const last = this.builder.items().at(-1)
      if (last?.kind === 'notice' && last.notice === 'limit') return
      const wait = agyResetMs(message)
      this.builder.notice(`l${step}`, 'limit', CHAT_TEXT.agyLimit, at, wait !== null && at !== undefined ? at + wait : undefined)
      return
    }
    if (RETRY.test(message)) return
    this.builder.notice(`e${step}`, 'error', message, at)
  }
}
