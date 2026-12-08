import type { AgentKind } from './types'

export type McpDraftScope = 'user' | 'project' | 'shared'
export type McpDraftTransport = 'stdio' | 'http' | 'sse'

export interface McpDraftPair {
  key: string
  value: string
  /** The value is secret and unchanged: the main process keeps the one already in the file. */
  keep?: boolean
}

/** What the Add and Edit form sends: ids and validated fields, never a file path. */
export interface McpDraft {
  name: string
  agents: AgentKind[]
  scope: McpDraftScope
  /** The Dawsha project a project or shared scope belongs to. */
  projectId: string | null
  transport: McpDraftTransport
  command: string
  args: string[]
  env: McpDraftPair[]
  url: string
  headers: McpDraftPair[]
}

export type McpDraftErrors = Partial<Record<'name' | 'agents' | 'scope' | 'command' | 'args' | 'url', string>> & Record<string, string | undefined>

export const LIMITS = { name: 64, command: 1000, arg: 2000, args: 100, pairs: 100, key: 200, value: 4000, url: 2000 } as const

const NAME = /^[\p{L}\p{N}][\p{L}\p{N} _.-]*$/u
const CODEX_NAME = /^[A-Za-z0-9_-]+$/
const ENV_KEY = /^[A-Za-z_][A-Za-z0-9_]*$/
const HEADER_KEY = /^[A-Za-z0-9!#$%&'*+.^_`|~-]+$/
const RESERVED = new Set(['__proto__', 'constructor', 'prototype'])
const LINE_BREAK = /[\r\n\0]/

export const AGENT_LABEL: Record<AgentKind, string> = { claude: 'Claude Code', codex: 'Codex', gemini: 'Gemini' }

function nameError(name: string, agents: readonly AgentKind[]): string | null {
  if (name.trim() === '') return 'Enter a name for the server.'
  if (name.length > LIMITS.name) return `Use ${LIMITS.name} characters or fewer.`
  if (RESERVED.has(name) || !NAME.test(name)) return 'Start with a letter or digit, then use letters, digits, spaces, dots, dashes and underscores.'
  if (agents.includes('codex') && !CODEX_NAME.test(name)) return 'Codex names use letters, digits, dashes and underscores, with no spaces.'
  return null
}

function pairErrors(pairs: readonly McpDraftPair[], prefix: string, keyPattern: RegExp, noun: string): Record<string, string> {
  const errors: Record<string, string> = {}
  const seen = new Set<string>()
  pairs.forEach((pair, index) => {
    const key = `${prefix}${index}`
    if (pair.key === '' || pair.key.length > LIMITS.key || !keyPattern.test(pair.key)) {
      errors[key] = prefix === 'env' ? 'Variable names use letters, digits and underscores, with no spaces.' : `Enter a valid ${noun} name, with no spaces.`
    } else if (seen.has(pair.key.toLowerCase())) errors[key] = `${noun[0].toUpperCase()}${noun.slice(1)} names must be different.`
    else if (pair.value.length > LIMITS.value || LINE_BREAK.test(pair.value)) errors[key] = 'That value is too long or has a line break.'
    seen.add(pair.key.toLowerCase())
  })
  return errors
}

function urlError(url: string): string | null {
  const message = 'Enter a full address that starts with http:// or https://.'
  if (url.length > LIMITS.url || LINE_BREAK.test(url)) return message
  try {
    const parsed = new URL(url)
    return (parsed.protocol === 'http:' || parsed.protocol === 'https:') && parsed.hostname !== '' ? null : message
  } catch {
    return message
  }
}

function transportErrors(draft: McpDraft): McpDraftErrors {
  if (draft.transport === 'stdio') {
    const errors: McpDraftErrors = pairErrors(draft.env, 'env', ENV_KEY, 'variable')
    if (draft.command.trim() === '') errors.command = 'Enter the program to run, for example npx or uvx.'
    else if (draft.command.length > LIMITS.command || LINE_BREAK.test(draft.command)) errors.command = 'That command is too long or has a line break.'
    if (draft.args.length > LIMITS.args || draft.args.some((arg) => arg.length > LIMITS.arg || LINE_BREAK.test(arg))) errors.args = 'There are too many arguments, or one is too long.'
    return errors
  }
  const errors: McpDraftErrors = pairErrors(draft.headers, 'hdr', HEADER_KEY, 'header')
  const url = urlError(draft.url.trim())
  if (url) errors.url = url
  return errors
}

/** The problems with a draft, by field; empty when it can be saved. Names must also be unique per agent and scope, which needs the files (see `takenNames`). */
export function validateDraft(draft: McpDraft): McpDraftErrors {
  const errors: McpDraftErrors = {}
  const name = nameError(draft.name, draft.agents)
  if (name) errors.name = name
  if (draft.agents.length === 0) errors.agents = 'Choose at least one agent.'
  if (draft.scope !== 'user' && (draft.agents.some((agent) => agent !== 'claude') || draft.projectId === null)) errors.scope = 'Choose a project, and only Claude Code can use project scopes.'
  if (draft.agents.includes('codex') && draft.transport === 'sse') errors.transport = 'Codex does not support SSE. Choose HTTP or Command.'
  if (draft.env.length > LIMITS.pairs || draft.headers.length > LIMITS.pairs) errors.env0 = 'There are too many entries.'
  return { ...transportErrors(draft), ...errors }
}

export const hasErrors = (errors: McpDraftErrors): boolean => Object.values(errors).some(Boolean)

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)

function pairsOf(value: unknown): McpDraftPair[] | null {
  if (!Array.isArray(value) || value.length > LIMITS.pairs) return null
  const pairs: McpDraftPair[] = []
  for (const item of value) {
    if (!isRecord(item) || typeof item.key !== 'string' || typeof item.value !== 'string' || item.key.length > LIMITS.key || item.value.length > LIMITS.value) return null
    pairs.push({ key: item.key, value: item.value, keep: item.keep === true })
  }
  return pairs
}

const AGENTS: readonly string[] = ['claude', 'codex', 'gemini']

/** The IPC boundary: the draft with every field checked for type and length, or null when the request is malformed. */
export function parseDraft(raw: unknown): McpDraft | null {
  if (!isRecord(raw)) return null
  const { name, command, url, scope, transport, projectId, agents, args } = raw
  const env = pairsOf(raw.env)
  const headers = pairsOf(raw.headers)
  const argList = Array.isArray(args) && args.length <= LIMITS.args && args.every((arg) => typeof arg === 'string' && arg.length <= LIMITS.arg) ? (args as string[]) : null
  const agentList = Array.isArray(agents) && agents.length <= 3 && agents.every((agent) => typeof agent === 'string' && AGENTS.includes(agent)) ? ([...new Set(agents)] as AgentKind[]) : null
  const textOk = (value: unknown, max: number): value is string => typeof value === 'string' && value.length <= max
  const idOk = projectId === null || (typeof projectId === 'string' && projectId.length > 0 && projectId.length <= 200)
  if (!textOk(name, LIMITS.name) || !textOk(command, LIMITS.command) || !textOk(url, LIMITS.url) || !env || !headers || !argList || !agentList || !idOk) return null
  if (scope !== 'user' && scope !== 'project' && scope !== 'shared') return null
  if (transport !== 'stdio' && transport !== 'http' && transport !== 'sse') return null
  return { name, agents: agentList, scope, projectId: projectId as string | null, transport, command, args: argList, env, url, headers }
}
