/**
 * Pure steps for Codex sub-agents. The parent's rollout says which agents it spawned and what it heard from them
 * (collaboration tool calls and events); each agent writes its own rollout, whose session_meta names its parent.
 * Only names, states, short activity phrases and the final report leave these parsers, never prompts or raw records.
 */
import { BACKGROUND_MAX, BACKGROUND_RESULT_LINES, BACKGROUND_RESULT_MAX, BACKGROUND_TITLE_MAX, type BackgroundTask } from './chatBackground'
import type { HelperEntry, HelperStatus } from './chatInventory'
import { boundText } from './chatLog'
import { HELPER_ACTIVITIES_KEPT, HELPER_STALE_MS, sortHelpers, toolPhrase } from './inventoryHelpers'
import { asTime, cleanText, isRecord, parseJson, type Json } from './transcript'

const AGENTS_KEPT = 100
const CALLS_KEPT = 200
const NAME_MAX = 160
const ROOT = '/root'
const AGENT_TOOLS: ReadonlySet<string> = new Set(['spawn_agent', 'wait_agent', 'wait', 'list_agents', 'send_input', 'followup_task', 'close_agent', 'interrupt_agent', 'resume_agent'])

const str = (value: unknown): string => (typeof value === 'string' ? value.trim() : '')
const name = (value: unknown): string => str(value).slice(0, NAME_MAX)
const report = (value: unknown): string => boundText(cleanText(str(value)).trim(), BACKGROUND_RESULT_MAX, BACKGROUND_RESULT_LINES).text
const record = (value: unknown): Json => {
  const parsed = typeof value === 'string' ? parseJson(value) : value
  return isRecord(parsed) ? parsed : {}
}

interface State {
  status: HelperStatus
  result: string
}

/** An agent's state in any of the spellings Codex uses: "running", {completed: "..."}, {status, message}. */
function stateOf(value: unknown): State | null {
  const shape = isRecord(value) ? value : null
  const word = (shape ? str(shape.status) || Object.keys(shape)[0] || '' : str(value)).toLowerCase().replace(/_/g, '')
  const result = shape ? report(shape.message ?? shape.completed ?? shape.errored) : ''
  if (word === 'pendinginit' || word === 'running') return { status: 'running', result: '' }
  if (word === 'completed') return { status: 'done', result }
  if (word === 'errored' || word === 'failed') return { status: 'failed', result }
  if (word === 'interrupted' || word === 'shutdown') return { status: 'stopped', result }
  return null
}

/** What the parent's log knows about one agent it started. */
export interface CodexAgentSignal {
  /** Its thread id; empty until the log names it (v2 spawn results give the path only). */
  threadId: string
  path: string
  /** The call that spawned it. */
  launchId: string
  role: string
  nickname: string
  status: HelperStatus
  /** When `status` was said, and when the agent was started; ms, 0 when unknown. */
  statusAt: number
  startedAt: number
  result: string
}

interface Call {
  tool: string
  args: Json
  at: number
}

type Identity = Partial<Pick<CodexAgentSignal, 'threadId' | 'path' | 'launchId' | 'role' | 'nickname' | 'startedAt'>>

export interface CodexAgentTracker {
  feed(text: string): void
  record(entry: Json): void
  snapshot(): CodexAgentSignal[]
}

export function createCodexAgentTracker(): CodexAgentTracker {
  let agents: CodexAgentSignal[] = []
  const calls = new Map<string, Call>()

  const find = (ref: string): number => (ref === '' ? -1 : agents.findIndex((agent) => agent.threadId === ref || agent.path === ref || agent.path === `${ROOT}/${ref}`))

  /** Adds an agent, or fills in what is now known about one. */
  function link(identity: Identity): number {
    let index = identity.threadId ? agents.findIndex((agent) => agent.threadId === identity.threadId) : -1
    if (index < 0 && identity.launchId) index = agents.findIndex((agent) => agent.launchId === identity.launchId)
    if (index < 0 && identity.path) index = agents.findIndex((agent) => agent.path === identity.path && (!agent.threadId || !identity.threadId))
    const fill = (entry: CodexAgentSignal): CodexAgentSignal => ({
      ...entry,
      threadId: entry.threadId || identity.threadId || '',
      path: entry.path || identity.path || '',
      role: entry.role || identity.role || '',
      nickname: entry.nickname || identity.nickname || '',
      launchId: entry.launchId || identity.launchId || '',
      startedAt: entry.startedAt || identity.startedAt || 0
    })
    if (index < 0) {
      const fresh: CodexAgentSignal = { threadId: '', path: '', launchId: '', role: '', nickname: '', status: 'running', statusAt: identity.startedAt ?? 0, startedAt: 0, result: '' }
      agents = [...agents, fill(fresh)].slice(-AGENTS_KEPT)
      return agents.length - 1
    }
    agents = agents.map((entry, at) => (at === index ? fill(entry) : entry))
    return index
  }

  function set(index: number, state: State | null, at: number): void {
    if (index < 0 || !state || at < agents[index].statusAt) return
    agents = agents.map((agent, i) => (i === index ? { ...agent, status: state.status, statusAt: at, result: state.result || (state.status === agent.status ? agent.result : '') } : agent))
  }

  const say = (ref: string, value: unknown, at: number): void => set(find(ref), stateOf(value), at)

  /** Closing or interrupting stops a running agent; a finished one stays finished. */
  function end(ref: string, previous: unknown, at: number): void {
    const state = stateOf(previous)
    const index = find(ref)
    if (index < 0) return
    if (state && state.status !== 'running') set(index, state, at)
    else if (state || agents[index].status === 'running') set(index, { status: 'stopped', result: '' }, at)
  }

  function output(callId: string, value: unknown, at: number): void {
    const call = calls.get(callId)
    if (!call) return
    calls.delete(callId)
    const data = record(value)
    const target = str(call.args.target) || str(call.args.id)
    if (call.tool === 'spawn_agent') {
      const threadId = str(data.agent_id)
      const path = str(data.task_name)
      if (threadId === '' && path === '') return
      link({ threadId, path, launchId: callId, role: name(call.args.agent_type), nickname: name(data.nickname), startedAt: call.at })
    } else if (call.tool === 'wait_agent' || call.tool === 'wait') {
      for (const [ref, state] of Object.entries(record(data.status))) say(ref, state, at)
    } else if (call.tool === 'list_agents' && Array.isArray(data.agents)) {
      for (const entry of data.agents) if (isRecord(entry)) say(str(entry.agent_name), entry.agent_status, at)
    } else if (call.tool === 'close_agent' || call.tool === 'interrupt_agent') {
      if (Object.keys(data).length > 0) end(target, data.previous_status ?? data.status, at)
    } else if (call.tool === 'followup_task' || call.tool === 'send_input' || call.tool === 'resume_agent') {
      const failed = typeof value === 'string' && /\b(error|fail|not found|unknown)/i.test(value) && Object.keys(data).length === 0
      if (!failed) set(find(target), { status: 'running', result: '' }, at)
    }
  }

  /** Agents report back as a message to the parent: a FINAL_ANSWER envelope, or a <subagent_notification> block. */
  function message(payload: Json, at: number): void {
    const content = Array.isArray(payload.content) ? payload.content.map((part) => (isRecord(part) ? str(part.text) : '')).join('\n') : str(payload.message)
    if (payload.type === 'agent_message' && str(payload.author) !== '') {
      const answer = /Message Type: FINAL_ANSWER[\s\S]*?Payload:\n?([\s\S]*)$/.exec(content)
      if (answer) set(find(str(payload.author)), { status: 'done', result: report(answer[1]) }, at)
      return
    }
    for (const block of content.matchAll(/<subagent_notification>([\s\S]*?)<\/subagent_notification>/g)) {
      const data = record(block[1].trim())
      say(str(data.agent_path) || str(data.agent_id), data.status, at)
    }
  }

  function activity(entry: Json, callId: string, at: number): void {
    const threadId = str(entry.agent_thread_id)
    const path = name(entry.agent_path)
    const kind = str(entry.kind).toLowerCase()
    if ((threadId === '' && path === '') || path === ROOT) return
    const index = link({ threadId, path, ...(kind === 'started' ? { launchId: callId, startedAt: at } : {}) })
    if (kind === 'started') set(index, { status: 'running', result: '' }, at)
    else if (kind === 'interrupted') set(index, { status: 'stopped', result: '' }, at)
  }

  function collabItem(item: Json, at: number): void {
    const tool = str(item.tool).toLowerCase().replace(/_/g, '')
    const states = record(item.agents_states)
    for (const ref of Array.isArray(item.receiver_thread_ids) ? item.receiver_thread_ids.map(str) : []) {
      if (tool === 'spawnagent') link({ threadId: ref, launchId: str(item.id), startedAt: at })
      say(ref, states[ref], at)
    }
  }

  function event(payload: Json, at: number): void {
    const type = str(payload.type)
    if (type === 'sub_agent_activity') activity(payload, str(payload.event_id), at)
    else if (type === 'item_completed' && isRecord(payload.item)) {
      if (payload.item.type === 'SubAgentActivity') activity(payload.item, str(payload.item.id), at)
      else if (payload.item.type === 'CollabAgentToolCall') collabItem(payload.item, at)
    } else if (type === 'collab_agent_spawn_end') {
      const threadId = str(payload.new_thread_id)
      if (threadId === '') return
      const launchId = str(payload.call_id)
      set(link({ threadId, launchId, role: name(payload.new_agent_role) || name(calls.get(launchId)?.args.agent_type), nickname: name(payload.new_agent_nickname), startedAt: at }), stateOf(payload.status), at)
    } else if (type === 'collab_agent_interaction_end' || type === 'collab_resume_end') say(str(payload.receiver_thread_id), payload.status, at)
    else if (type === 'collab_waiting_end') {
      for (const [ref, state] of Object.entries(record(payload.statuses))) say(ref, state, at)
      for (const entry of Array.isArray(payload.agent_statuses) ? payload.agent_statuses : []) if (isRecord(entry)) say(str(entry.thread_id), entry.status, at)
    } else if (type === 'collab_close_end') end(str(payload.receiver_thread_id), payload.status, at)
    else if (type === 'user_message') message(payload, at)
  }

  function entry(line: Json): void {
    if (!isRecord(line.payload)) return
    const payload = line.payload
    const at = asTime(line.timestamp) ?? 0
    if (line.type === 'event_msg') return event(payload, at)
    if (line.type !== 'response_item') return
    if (payload.type === 'function_call') {
      const tool = str(payload.name).split('.').pop() ?? ''
      if (!AGENT_TOOLS.has(tool) || str(payload.namespace).startsWith('mcp')) return
      calls.set(str(payload.call_id), { tool, args: record(payload.arguments), at })
      while (calls.size > CALLS_KEPT) calls.delete(calls.keys().next().value as string)
    } else if (payload.type === 'function_call_output') output(str(payload.call_id), payload.output, at)
    else if (payload.type === 'agent_message' || (payload.type === 'message' && payload.role === 'user')) message(payload, at)
  }

  return {
    record: entry,
    feed(text) {
      for (const line of text.split('\n')) {
        const parsed = line.startsWith('{') ? parseJson(line) : null
        if (isRecord(parsed)) entry(parsed)
      }
    },
    snapshot: () => agents
  }
}

export interface CodexChildMeta {
  id: string
  parentId: string
  path: string
  nickname: string
  role: string
  startedAt: number
}

function metaPayload(firstLine: string): Json | null {
  const raw = parseJson(firstLine)
  return isRecord(raw) && raw.type === 'session_meta' && isRecord(raw.payload) ? raw.payload : null
}

/** A rollout Codex wrote for a sub-agent of any kind, which never belongs in a list of the user's sessions. */
export function isSubagentRollout(firstLine: string): boolean {
  const meta = metaPayload(firstLine)
  return meta !== null && (meta.thread_source === 'subagent' || (isRecord(meta.source) && meta.source.subagent !== undefined))
}

/** The head of a spawned agent's rollout, or null when it names no parent thread. */
export function parseCodexChildMeta(firstLine: string): CodexChildMeta | null {
  const meta = metaPayload(firstLine)
  if (!meta) return null
  const subagent = record(record(meta.source).subagent)
  const spawn = record(subagent.thread_spawn)
  const id = str(meta.id)
  const parentId = str(spawn.parent_thread_id) || str(meta.parent_thread_id)
  if (id === '' || parentId === '' || id === parentId) return null
  return {
    id,
    parentId,
    path: name(spawn.agent_path) || name(meta.agent_path),
    nickname: name(spawn.agent_nickname) || name(meta.agent_nickname),
    role: name(spawn.agent_role) || name(meta.agent_role),
    startedAt: asTime(meta.timestamp) ?? 0
  }
}

export interface CodexChildLog {
  model: string
  /** Oldest first. */
  activities: string[]
  tokens: number
  status: HelperStatus
  /** When its latest turn started or ended; 0 before the first. */
  statusAt: number
  lastAt: number
  result: string
}

export const EMPTY_CODEX_CHILD: CodexChildLog = { model: '', activities: [], tokens: 0, status: 'running', statusAt: 0, lastAt: 0, result: '' }

const patchFile = (patch: string): string => /\*\*\* (?:Update|Add|Delete) File: (.+)/.exec(patch)?.[1].trim() ?? ''

/** What a tool record of an agent's own rollout says it is doing, or '' for other records. */
function phraseOf(payload: Json): string {
  if (payload.type === 'custom_tool_call') {
    const file = patchFile(str(payload.input))
    return file ? toolPhrase('edit', { file_path: file }) : toolPhrase(str(payload.name), {})
  }
  if (payload.type !== 'function_call') return ''
  const args = record(payload.arguments)
  const command = args.cmd ?? args.command
  if (command !== undefined) return toolPhrase('bash', { command: Array.isArray(command) ? String(command[command.length - 1] ?? '') : command })
  return toolPhrase(str(payload.name), args)
}

export function createCodexChildParser(): { feed(text: string): void; snapshot(): CodexChildLog } {
  let log = EMPTY_CODEX_CHILD
  function take(line: Json): void {
    if (!isRecord(line.payload)) return
    const payload = line.payload
    const at = asTime(line.timestamp) ?? 0
    log = { ...log, lastAt: Math.max(log.lastAt, at) }
    if (line.type === 'turn_context') log = { ...log, model: name(payload.model) || log.model }
    else if (line.type === 'response_item') {
      const phrase = phraseOf(payload)
      if (phrase !== '' && log.activities[log.activities.length - 1] !== phrase) log = { ...log, activities: [...log.activities, phrase].slice(-HELPER_ACTIVITIES_KEPT) }
    } else if (line.type !== 'event_msg') return
    // A forked agent's rollout begins with a copy of its parent's history, so each new turn starts its activity afresh.
    else if (payload.type === 'task_started') log = { ...log, activities: [], status: 'running', statusAt: at, result: '' }
    else if (payload.type === 'task_complete') log = { ...log, status: 'done', statusAt: at, result: report(payload.last_agent_message) }
    else if (payload.type === 'turn_aborted') log = { ...log, status: 'stopped', statusAt: at }
    else if (payload.type === 'error') log = { ...log, status: 'failed', statusAt: at, result: report(payload.message) }
    else if (payload.type === 'token_count') {
      const tokens = record(record(payload.info).total_token_usage).output_tokens
      if (typeof tokens === 'number' && tokens > 0) log = { ...log, tokens }
    }
  }
  return {
    feed(text) {
      for (const line of text.split('\n')) {
        const parsed = line.startsWith('{') ? parseJson(line) : null
        if (isRecord(parsed)) take(parsed)
      }
    },
    snapshot: () => log
  }
}

export interface CodexAgent {
  id: string
  launchId: string
  path: string
  nickname: string
  role: string
  model: string
  status: HelperStatus
  startedAt: number
  /** 0 while running. */
  endedAt: number
  tokens: number
  activities: string[]
  result: string
}

function joinAgent(signal: CodexAgentSignal | undefined, child: { meta: CodexChildMeta; log: CodexChildLog } | undefined, now: number): CodexAgent {
  const meta = child?.meta
  const log = child?.log ?? EMPTY_CODEX_CHILD
  // The newest word wins: the agent's own turn markers, or what the parent was told.
  const fromParent = signal !== undefined && signal.statusAt > log.statusAt
  const said = fromParent ? signal.status : log.status
  const lastAt = Math.max(log.lastAt, signal?.statusAt ?? 0, meta?.startedAt ?? 0)
  const status = said === 'running' && lastAt > 0 && now - lastAt > HELPER_STALE_MS ? 'stopped' : said
  const id = meta?.id || signal?.threadId || signal?.launchId || signal?.path || ''
  return {
    id: id.replace(/[^\w-]+/g, '-'),
    launchId: signal?.launchId || id,
    path: meta?.path || signal?.path || '',
    nickname: meta?.nickname || signal?.nickname || '',
    role: meta?.role || signal?.role || '',
    model: log.model,
    status,
    startedAt: meta?.startedAt || signal?.startedAt || 0,
    endedAt: status === 'running' ? 0 : fromParent ? signal.statusAt : log.statusAt || lastAt,
    tokens: log.tokens,
    activities: log.activities,
    result: log.result || signal?.result || ''
  }
}

/** Joins what the parent's log says with the agents' own rollouts, by thread id, else by path. */
export function mergeCodexAgents(signals: readonly CodexAgentSignal[], children: readonly { meta: CodexChildMeta; log: CodexChildLog }[], now: number): CodexAgent[] {
  const used = new Set<CodexAgentSignal>()
  const joined = children.map((child) => {
    const signal = signals.find((entry) => !used.has(entry) && (entry.threadId ? entry.threadId === child.meta.id : entry.path !== '' && entry.path === child.meta.path))
    if (signal) used.add(signal)
    return joinAgent(signal, child, now)
  })
  return [...joined, ...signals.filter((signal) => !used.has(signal)).map((signal) => joinAgent(signal, undefined, now))]
}

const titleOf = (agent: CodexAgent): string => boundText(cleanText(agent.path || agent.nickname || 'Background agent'), BACKGROUND_TITLE_MAX).text

export function codexHelpers(agents: readonly CodexAgent[]): HelperEntry[] {
  return sortHelpers(
    agents.map((agent) => ({
      id: agent.id,
      type: agent.role || 'agent',
      description: titleOf(agent),
      model: agent.model,
      status: agent.status,
      startedAt: agent.startedAt,
      endedAt: agent.endedAt,
      durationMs: agent.endedAt > 0 && agent.startedAt > 0 ? Math.max(0, agent.endedAt - agent.startedAt) : 0,
      tokens: agent.tokens,
      tokensFinal: agent.status !== 'running' && agent.tokens > 0,
      activity: agent.activities.length ? `${titleOf(agent)} · ${agent.activities[agent.activities.length - 1]}` : '',
      recent: agent.activities,
      branch: '',
      worktree: ''
    }))
  )
}

/** The agents as the chat's background work, oldest first. */
export function codexBackgroundTasks(agents: readonly CodexAgent[]): BackgroundTask[] {
  return [...agents]
    .sort((a, b) => a.startedAt - b.startedAt)
    .slice(-BACKGROUND_MAX)
    .map((agent) => ({
      id: agent.id,
      launchId: agent.launchId,
      kind: 'agent' as const,
      title: titleOf(agent),
      ...(agent.role ? { agentType: agent.role } : {}),
      startedAt: agent.startedAt,
      status: agent.status,
      ...(agent.endedAt > 0 ? { finishedAt: agent.endedAt } : {}),
      ...(agent.status !== 'running' && agent.result ? { resultPreview: agent.result } : {})
    }))
}
