import { AGENTS, AGENT_NAMES, isAgent } from './agents'
import type { AgentKind, TabAgent } from './types'

export const PROMPT_MAX_BYTES = 16 * 1024
export const NAME_MAX = 60
export const CWD_MAX = 1024
export const LINES_DEFAULT = 40
export const LINES_MAX = 500
export const TIMEOUT_MAX_MS = 60 * 60 * 1000
export const START_READY_MS = 30_000
export const WAIT_DEFAULT_MS = 300_000
export const PROMPT_START_MS = 5_000
export const APPROVAL_TIMEOUT_MS = 120_000

export type AgentControlCode =
  | 'agent_control_off'
  | 'unauthorized'
  | 'agent_not_allowed'
  | 'bad_args'
  | 'rate_limited'
  | 'agent_limit'
  | 'agent_depth'
  | 'not_found'
  | 'invalid_cwd'
  | 'agent_not_ready'
  | 'agent_blocked'
  | 'agent_prompt_stalled'
  | 'agent_exited'
  | 'timeout'
  | 'approval_denied'
  | 'approval_timeout'
  | 'not_opened_by_you'
  | 'dawsha_unavailable'

export type WaitTarget = 'idle' | 'blocked' | 'done'
export const WAIT_TARGETS: readonly WaitTarget[] = ['idle', 'blocked', 'done']

export type AgentAction =
  | { kind: 'list' }
  | { kind: 'start'; agent: AgentKind; cwd?: string; name?: string; prompt?: string; focus: boolean }
  | { kind: 'prompt'; id: string; text: string; wait: boolean; timeoutMs?: number }
  | { kind: 'wait'; id: string; until: WaitTarget; timeoutMs?: number }
  | { kind: 'read'; id: string; lines: number }
  | { kind: 'close'; id: string }
  | { kind: 'skill' }

export type AgentActionKind = AgentAction['kind']

export interface AgentControlError {
  code: AgentControlCode
  message: string
}

export type Envelope = { ok: true; result: unknown } | { ok: false; error: AgentControlError }

export type ParsedAgentArgs = { ok: true; action: AgentAction } | { ok: false; error: AgentControlError }

export const okEnvelope = (result: unknown): Envelope => ({ ok: true, result })
export const errorEnvelope = (code: AgentControlCode, message: string): Envelope => ({ ok: false, error: { code, message } })

export const CONTROL_OFF_HINT = 'Agent control is off. The person using Dawsha can turn it on in Settings > Agent status > Agents controlling Dawsha.'

const ID_PATTERN = /^[A-Za-z0-9_-]{1,64}$/
const CONTROL_CHARS = /[\u0000-\u001f\u007f]/
const bad = (message: string): ParsedAgentArgs => ({ ok: false, error: { code: 'bad_args', message } })

export const isValidId = (value: unknown): boolean => typeof value === 'string' && ID_PATTERN.test(value)
export const byteLength = (text: string): number => new TextEncoder().encode(text).length

interface Flags {
  positional: string[]
  values: Map<string, string>
  switches: Set<string>
  error?: string
}

const VALUE_FLAGS = new Set(['--cwd', '--name', '--prompt', '--timeout', '--until', '--lines'])
const SWITCH_FLAGS = new Set(['--no-focus', '--wait'])

function readFlags(args: readonly string[]): Flags {
  const flags: Flags = { positional: [], values: new Map(), switches: new Set() }
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i]
    if (arg === '--') {
      flags.positional.push(...args.slice(i + 1))
      break
    }
    if (!arg.startsWith('--')) {
      flags.positional.push(arg)
      continue
    }
    const cut = arg.indexOf('=')
    const key = cut < 0 ? arg : arg.slice(0, cut)
    if (SWITCH_FLAGS.has(key) && cut < 0) flags.switches.add(key)
    else if (VALUE_FLAGS.has(key)) {
      const value = cut < 0 ? args[(i += 1)] : arg.slice(cut + 1)
      if (value === undefined) flags.error = `${key} needs a value.`
      else if (flags.values.has(key)) flags.error = `${key} was given twice.`
      else flags.values.set(key, value)
    } else flags.error = `Unknown option '${arg}'.`
  }
  return flags
}

function readInteger(raw: string | undefined, name: string, min: number, max: number): number | string | undefined {
  if (raw === undefined) return undefined
  if (!/^\d{1,9}$/.test(raw)) return `${name} must be a whole number.`
  const value = Number(raw)
  return value < min || value > max ? `${name} must be between ${min} and ${max}.` : value
}

const idProblem = (id: string | undefined, command: string): string | null =>
  id === undefined ? `${command} needs a session id. Run dawsha agent list.` : isValidId(id) ? null : `'${id.slice(0, 40)}' is not a session id.`

function allowOnly(flags: Flags, values: readonly string[], switches: readonly string[], command: string): string | null {
  const stray = [...flags.values.keys()].find((key) => !values.includes(key)) ?? [...flags.switches].find((key) => !switches.includes(key))
  return stray ? `${command} does not take ${stray}.` : null
}

function parseStart(flags: Flags): ParsedAgentArgs {
  const [kind, extra] = flags.positional
  if (kind === undefined) return bad('start needs an agent: claude, codex or gemini.')
  if (!isAgent(kind)) return bad(`Unknown agent '${kind.slice(0, 40)}'. Use claude, codex or gemini.`)
  if (extra !== undefined) return bad(`Unexpected argument '${extra.slice(0, 40)}'.`)
  const stray = allowOnly(flags, ['--cwd', '--name', '--prompt'], ['--no-focus'], 'start')
  if (stray) return bad(stray)
  const cwd = flags.values.get('--cwd')
  const name = flags.values.get('--name')
  const prompt = flags.values.get('--prompt')
  if (cwd !== undefined && (cwd.trim() === '' || cwd.length > CWD_MAX || cwd.includes('\u0000'))) return bad(`--cwd must be a folder path of at most ${CWD_MAX} characters.`)
  if (name !== undefined && (name.trim() === '' || name.length > NAME_MAX || CONTROL_CHARS.test(name))) return bad(`--name must be 1 to ${NAME_MAX} characters without control characters.`)
  if (prompt !== undefined && (prompt.trim() === '' || byteLength(prompt) > PROMPT_MAX_BYTES)) return bad(`--prompt must be 1 byte to ${PROMPT_MAX_BYTES / 1024} KB.`)
  return { ok: true, action: { kind: 'start', agent: kind, ...(cwd !== undefined ? { cwd } : {}), ...(name !== undefined ? { name } : {}), ...(prompt !== undefined ? { prompt } : {}), focus: !flags.switches.has('--no-focus') } }
}

function parsePrompt(flags: Flags): ParsedAgentArgs {
  const [id, text, extra] = flags.positional
  const problem = idProblem(id, 'prompt') ?? allowOnly(flags, ['--timeout'], ['--wait'], 'prompt')
  if (problem) return bad(problem)
  if (text === undefined || text.trim() === '') return bad('prompt needs the text to send, in quotes.')
  if (extra !== undefined) return bad('Put the prompt text in one pair of quotes.')
  if (byteLength(text) > PROMPT_MAX_BYTES) return bad(`The prompt is larger than ${PROMPT_MAX_BYTES / 1024} KB.`)
  const timeout = readInteger(flags.values.get('--timeout'), '--timeout', 1000, TIMEOUT_MAX_MS)
  if (typeof timeout === 'string') return bad(timeout)
  return { ok: true, action: { kind: 'prompt', id, text, wait: flags.switches.has('--wait'), ...(timeout !== undefined ? { timeoutMs: timeout } : {}) } }
}

function parseWait(flags: Flags): ParsedAgentArgs {
  const [id, extra] = flags.positional
  const problem = idProblem(id, 'wait') ?? allowOnly(flags, ['--until', '--timeout'], [], 'wait')
  if (problem) return bad(problem)
  if (extra !== undefined) return bad(`Unexpected argument '${extra.slice(0, 40)}'.`)
  const until = flags.values.get('--until')
  if (!WAIT_TARGETS.includes(until as WaitTarget)) return bad('wait needs --until idle, blocked or done.')
  const timeout = readInteger(flags.values.get('--timeout'), '--timeout', 1000, TIMEOUT_MAX_MS)
  if (typeof timeout === 'string') return bad(timeout)
  return { ok: true, action: { kind: 'wait', id: id as string, until: until as WaitTarget, ...(timeout !== undefined ? { timeoutMs: timeout } : {}) } }
}

function parseIdOnly(kind: 'read' | 'close', flags: Flags): ParsedAgentArgs {
  const [id, extra] = flags.positional
  const problem = idProblem(id, kind) ?? allowOnly(flags, kind === 'read' ? ['--lines'] : [], [], kind)
  if (problem) return bad(problem)
  if (extra !== undefined) return bad(`Unexpected argument '${extra.slice(0, 40)}'.`)
  if (kind === 'close') return { ok: true, action: { kind: 'close', id: id as string } }
  const lines = readInteger(flags.values.get('--lines'), '--lines', 1, LINES_MAX)
  if (typeof lines === 'string') return bad(lines)
  return { ok: true, action: { kind: 'read', id: id as string, lines: lines ?? LINES_DEFAULT } }
}

/** The words after `dawsha agent`. Every argument is checked here, before anything is sent to a pane. */
export function parseAgentArgs(args: readonly string[]): ParsedAgentArgs {
  const [sub, ...rest] = args
  if (sub === undefined) return bad('agent needs list, start, prompt, wait, read, close or skill.')
  const flags = readFlags(rest)
  if (flags.error) return bad(flags.error)
  if (sub === 'list' || sub === 'skill') {
    if (flags.positional.length > 0 || flags.values.size > 0 || flags.switches.size > 0) return bad(`${sub} takes no arguments.`)
    return { ok: true, action: { kind: sub } }
  }
  if (sub === 'start') return parseStart(flags)
  if (sub === 'prompt') return parsePrompt(flags)
  if (sub === 'wait') return parseWait(flags)
  if (sub === 'read' || sub === 'close') return parseIdOnly(sub, flags)
  return bad(`Unknown agent command '${sub.slice(0, 40)}'. Use list, start, prompt, wait, read, close or skill.`)
}

export const agentName = (agent: TabAgent): string => AGENT_NAMES[agent]
export const ALL_CONTROL_AGENTS: readonly AgentKind[] = AGENTS

export const rateBucketOf = (action: AgentAction): 'start' | 'prompt' | 'other' =>
  action.kind === 'start' ? 'start' : action.kind === 'prompt' ? 'prompt' : 'other'
