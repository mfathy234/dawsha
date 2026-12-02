/**
 * Pure steps that fold one tool call into the inventory. Each takes the entry as it was (or undefined for a
 * first use) and returns a new one; the parser keeps the entries in maps so a long log stays linear.
 */
import type { TodoStatus } from './chatCards'
import {
  INVENTORY_MAX_CALLS,
  INVENTORY_MAX_COMMANDS,
  INVENTORY_SUMMARY_MAX,
  type CommandRun,
  type CommandSummary,
  type ConnectorCall,
  type ConnectorEntry,
  type FailedServer,
  type FileTouch,
  type GitChange,
  type InventoryPlan,
  type PlanStep,
  type SkillUse,
  type SkillVia
} from './chatInventory'
import { connectorKey, connectorName } from './connectorName'
import { flat, isRecord, type Json } from './transcript'

const STATUSES: ReadonlySet<string> = new Set(['pending', 'in_progress', 'completed'])
const STEP_MAX = 240
const str = (value: unknown): string => (typeof value === 'string' ? value.trim() : '')
const idOf = (value: unknown): string => (typeof value === 'number' && Number.isFinite(value) ? String(value) : str(value))
const statusOf = (value: unknown): TodoStatus => (typeof value === 'string' && STATUSES.has(value) ? (value as TodoStatus) : 'pending')

/** Steps from a list of objects, the text taken from the first key that has some. */
function stepsOf(raw: unknown, textKeys: readonly string[]): PlanStep[] {
  if (!Array.isArray(raw)) return []
  return raw.flatMap((item): PlanStep[] => {
    if (!isRecord(item)) return []
    const text = textKeys.map((key) => str(item[key])).find((value) => value !== '')?.slice(0, STEP_MAX) ?? ''
    if (text === '') return []
    const active = str(item.activeForm).slice(0, STEP_MAX)
    return [{ text, status: statusOf(item.status), ...(active ? { active } : {}) }]
  })
}

/** True for a plan tool an MCP server offers, such as mcp__helper-desk__plan. */
export const isMcpPlanTool = (name: string, input: Json): boolean => /^mcp__.+__plan$/i.test(name) && Array.isArray(input.steps)

/**
 * The to-do list after one call to a plan tool, or null when the call is not one or changes nothing.
 * `result` is what the log recorded the tool returned; TaskCreate's carries the new task's id.
 */
export function applyPlanCall(plan: InventoryPlan, name: string, input: Json, result: unknown, at: number): InventoryPlan | null {
  const tool = name.toLowerCase()
  const updatedAt = Math.max(at, plan.updatedAt)
  if (tool === 'todowrite') return { title: plan.title, steps: stepsOf(input.todos, ['content', 'text']), updatedAt }
  if (tool === 'update_plan') return { title: str(input.explanation).slice(0, STEP_MAX) || plan.title, steps: stepsOf(input.plan, ['step', 'text']), updatedAt }
  if (isMcpPlanTool(name, input)) {
    const title = typeof input.title === 'string' ? input.title.trim().slice(0, STEP_MAX) : plan.title
    return { title, steps: stepsOf(input.steps, ['text', 'content']), updatedAt }
  }
  if (tool === 'taskcreate') {
    const text = str(input.subject).slice(0, STEP_MAX)
    if (text === '') return null
    const made = isRecord(result) && isRecord(result.task) ? idOf(result.task.id) : ''
    const active = str(input.activeForm)
    const step: PlanStep = { text, status: 'pending', id: made || nextTaskId(plan), ...(active ? { active } : {}) }
    return { ...plan, steps: [...plan.steps, step], updatedAt }
  }
  if (tool === 'taskupdate') return updateTask(plan, input, updatedAt)
  return null
}

/** One past the highest numbered step, so a new task never takes the id of one still on the list after a delete. */
export function nextTaskId(plan: InventoryPlan): string {
  const numbers = plan.steps.map((step) => Number(step.id)).filter((id) => Number.isInteger(id))
  return String(Math.max(plan.steps.length, ...numbers) + 1)
}

function updateTask(plan: InventoryPlan, input: Json, updatedAt: number): InventoryPlan | null {
  const id = idOf(input.taskId)
  let index = plan.steps.findIndex((step) => step.id === id)
  if (index < 0 && /^\d+$/.test(id)) index = Number(id) - 1
  const old = plan.steps[index]
  if (!old) return null
  if (input.status === 'deleted') return { ...plan, steps: plan.steps.filter((_, at) => at !== index), updatedAt }
  const active = str(input.activeForm) || old.active
  const step: PlanStep = {
    ...old,
    text: str(input.subject).slice(0, STEP_MAX) || old.text,
    status: input.status === undefined ? old.status : statusOf(input.status),
    ...(active ? { active } : {})
  }
  return { ...plan, steps: plan.steps.map((current, at) => (at === index ? step : current)), updatedAt }
}

/** Input keys worth showing for a connector call, best first. */
const SUMMARY_KEYS = [
  'query', 'q', 'search', 'searchQuery', 'keyword', 'keywords', 'url', 'file_path', 'path', 'filename', 'fileName',
  'name', 'title', 'subject', 'threadId', 'messageId', 'documentId', 'spreadsheetId', 'fileId', 'pageId', 'eventId',
  'calendarId', 'id', 'email', 'channel', 'owner', 'repo', 'prompt', 'command'
]

const lastSegment = (value: string): string => (/[\\/]/.test(value) && !/^https?:/i.test(value) ? value.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? value : value)

/** The main argument of a call, short: the first well-known key with a value, else the first text or number. */
export function callSummary(input: unknown): string {
  if (!isRecord(input)) return ''
  const shown = (value: unknown): string => {
    if (typeof value === 'string' && value.trim() !== '') return flat(lastSegment(value.trim()), INVENTORY_SUMMARY_MAX)
    if (typeof value === 'number' && Number.isFinite(value)) return String(value)
    return ''
  }
  for (const key of SUMMARY_KEYS) {
    const value = shown(input[key])
    if (value !== '') return value
  }
  for (const value of Object.values(input)) {
    const text = shown(value)
    if (text !== '') return text
  }
  return ''
}

/** A connector with one more call. Calls past the cap drop the oldest, but the count keeps every one. */
export function addConnectorCall(entry: ConnectorEntry | undefined, server: string, call: ConnectorCall): ConnectorEntry {
  const calls = [...(entry?.calls ?? []), call]
  return {
    key: connectorKey(server),
    name: connectorName(server),
    server,
    count: (entry?.count ?? 0) + 1,
    failed: (entry?.failed ?? 0) + (call.failed ? 1 : 0),
    lastAt: Math.max(entry?.lastAt ?? 0, call.at),
    calls: calls.length > INVENTORY_MAX_CALLS ? calls.slice(-INVENTORY_MAX_CALLS) : calls
  }
}

/** A call already counted turned out to have failed, once its result arrived. */
export function failConnectorCall(entry: ConnectorEntry, callId: string): ConnectorEntry {
  const index = entry.calls.findIndex((call) => call.id === callId)
  if (index < 0 || entry.calls[index].failed) return entry
  return {
    ...entry,
    failed: entry.failed + 1,
    calls: entry.calls.map((call, at) => (at === index ? { ...call, failed: true } : call))
  }
}

export interface Touch {
  path: string
  kind: 'read' | 'edit' | 'create'
  added?: number
  removed?: number
  at: number
  byHelper: boolean
  /** Read from a shell command rather than a file tool. */
  viaShell?: boolean
}

/** A file with one more read, edit or create folded in. */
export function touchFile(entry: FileTouch | undefined, touch: Touch): FileTouch {
  const reads = (entry?.reads ?? 0) + (touch.kind === 'read' ? 1 : 0)
  const edits = (entry?.edits ?? 0) + (touch.kind === 'read' ? 0 : 1)
  return {
    path: entry?.path ?? touch.path,
    reads,
    edits,
    created: (entry?.created ?? false) || touch.kind === 'create',
    added: (entry?.added ?? 0) + (touch.added ?? 0),
    removed: (entry?.removed ?? 0) + (touch.removed ?? 0),
    lastAt: Math.max(entry?.lastAt ?? 0, touch.at),
    byHelper: (entry?.byHelper ?? true) && touch.byHelper,
    viaShell: (entry?.viaShell ?? true) && touch.viaShell === true,
    seenByGit: entry?.seenByGit ?? false
  }
}

/** One key per file for matching git's paths with the log's: forward slashes, and no case on Windows. */
const gitKey = (path: string): string => {
  const slashed = path.replace(/\\/g, '/')
  return /^[A-Za-z]:/.test(slashed) ? slashed.toLowerCase() : slashed
}

/**
 * The files with git's changes folded in. A file the log already shows edited keeps its own marks, and only
 * learns it was created; a file the log shows only read, or not at all, takes git's edit or create and is
 * marked seenByGit, because a script, a generator or inline code changed it where the log cannot see.
 */
export function mergeGitChanges(files: readonly FileTouch[], changes: readonly GitChange[], at: number): FileTouch[] {
  if (changes.length === 0) return [...files]
  const out = [...files]
  const index = new Map(out.map((file, position) => [gitKey(file.path), position]))
  for (const change of changes) {
    const key = gitKey(change.path)
    const position = index.get(key)
    const created = change.kind === 'create'
    if (position === undefined) {
      index.set(key, out.length)
      out.push({ path: change.path, reads: 0, edits: 1, created, added: 0, removed: 0, lastAt: at, byHelper: false, viaShell: false, seenByGit: true })
      continue
    }
    const file = out[position]
    if (file.edits > 0) {
      if (created && !file.created) out[position] = { ...file, created: true }
    } else out[position] = { ...file, edits: 1, created: file.created || created, seenByGit: true }
  }
  return out
}

/** The command summary with one more run. Runs past the cap drop the oldest, but the count keeps every one. */
export function addCommand(summary: CommandSummary, run: CommandRun, cap = INVENTORY_MAX_COMMANDS): CommandSummary {
  const recent = [run, ...summary.recent]
  return { count: summary.count + 1, failed: summary.failed + (run.failed ? 1 : 0), recent: recent.length > cap ? recent.slice(0, cap) : recent }
}

/** A run already counted turned out to have failed, once its result arrived. */
export function failCommand(summary: CommandSummary, id: string): CommandSummary {
  const index = summary.recent.findIndex((run) => run.id === id)
  if (index < 0 || summary.recent[index].failed) return summary
  return { ...summary, failed: summary.failed + 1, recent: summary.recent.map((run, at) => (at === index ? { ...run, failed: true } : run)) }
}

/** A skill with one more use. A known SKILL.md path is kept when this use names none. */
export function useSkill(entry: SkillUse | undefined, name: string, via: SkillVia, at: number, path?: string): SkillUse {
  const known = path ?? entry?.path
  return { name, uses: (entry?.uses ?? 0) + 1, lastAt: Math.max(entry?.lastAt ?? 0, at), via, ...(known ? { path: known } : {}) }
}

/**
 * The servers Claude Code reports as failed in a deferred_tools_delta attachment. Each such record restates the
 * servers failing at that moment, so the newest one replaces the older ones; a server that is back to "pending"
 * (a retry) or missing is no longer listed.
 */
export function failedServersOf(raw: unknown, at: number): FailedServer[] {
  if (!Array.isArray(raw)) return []
  return raw.flatMap((item): FailedServer[] => {
    if (!isRecord(item)) return []
    const server = str(item.name)
    if (server === '') return []
    const error = flat(str(item.error), INVENTORY_SUMMARY_MAX * 2)
    return [{ key: connectorKey(server), name: connectorName(server), server, error, at }]
  })
}

/** A failed server whose connector was called successfully after the failure is working again. */
export function stillFailed(failed: readonly FailedServer[], connectors: readonly ConnectorEntry[]): FailedServer[] {
  return failed.filter((server) => {
    const entry = connectors.find((connector) => connector.key === server.key)
    return !entry?.calls.some((call) => !call.failed && call.at > server.at)
  })
}
