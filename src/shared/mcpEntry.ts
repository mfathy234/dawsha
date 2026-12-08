import type { AgentKind } from './types'
import { maskArgs, maskUrl, type McpServerFull } from './mcp'
import type { McpDraft, McpDraftPair } from './mcpDraft'

type Json = Record<string, unknown>

/** The keys Dawsha writes in a JSON entry; any other key already in the entry is kept on edit. */
export const MANAGED_JSON_KEYS: readonly string[] = ['type', 'command', 'args', 'env', 'url', 'httpUrl', 'headers']
const MANAGED_TOML_KEYS: readonly string[] = ['command', 'args', 'env', 'url', 'http_headers']

const toObject = (pairs: readonly McpDraftPair[]): Record<string, string> => Object.fromEntries(pairs.map((pair) => [pair.key, pair.value]))

/** The fields of a server entry as the agent's own JSON file spells them. */
export function jsonEntry(agent: 'claude' | 'gemini', draft: McpDraft): Json {
  const headers = draft.headers.length > 0 ? { headers: toObject(draft.headers) } : {}
  if (draft.transport === 'stdio') {
    const base = { command: draft.command.trim(), args: draft.args, env: toObject(draft.env) }
    return agent === 'claude' ? { type: 'stdio', ...base } : base
  }
  if (agent === 'claude') return { type: draft.transport, url: draft.url.trim(), ...headers }
  return { [draft.transport === 'http' ? 'httpUrl' : 'url']: draft.url.trim(), ...headers }
}

const quote = (text: string): string => JSON.stringify(text)
const tomlKey = (key: string): string => (/^[A-Za-z0-9_-]+$/.test(key) ? key : quote(key))

export interface TomlParts {
  /** `key = value` lines that go right under the server's table header. */
  main: string[]
  /** Whole sub-tables, header included. */
  subs: string[][]
}

/** A Codex `[mcp_servers.<name>]` table's managed lines. */
export function tomlParts(name: string, draft: McpDraft): TomlParts {
  const sub = (title: string, pairs: readonly McpDraftPair[]): string[][] =>
    pairs.length === 0 ? [] : [[`[mcp_servers.${name}.${title}]`, ...pairs.map((pair) => `${tomlKey(pair.key)} = ${quote(pair.value)}`)]]
  if (draft.transport === 'stdio') {
    return { main: [`command = ${quote(draft.command.trim())}`, `args = [${draft.args.map(quote).join(', ')}]`], subs: sub('env', draft.env) }
  }
  return { main: [`url = ${quote(draft.url.trim())}`], subs: sub('http_headers', draft.headers) }
}

export const isManagedTomlKey = (key: string): boolean => MANAGED_TOML_KEYS.includes(key)

const sameLength = (a: readonly unknown[], b: readonly unknown[]): boolean => a.length === b.length

function keepPairs(pairs: readonly McpDraftPair[], original: readonly McpServerFull['entries'][number][], group: 'env' | 'headers'): McpDraftPair[] | null {
  const resolved: McpDraftPair[] = []
  for (const pair of pairs) {
    if (!pair.keep) {
      resolved.push(pair)
      continue
    }
    const found = original.find((entry) => entry.group === group && entry.key === pair.key)
    if (!found) return null
    resolved.push({ key: pair.key, value: found.value })
  }
  return resolved
}

function keepArgs(args: readonly string[], original: readonly string[]): string[] {
  const masked = maskArgs(original)
  return sameLength(args, original) ? args.map((arg, index) => (arg === masked[index] ? original[index] : arg)) : [...args]
}

/** The draft with every unchanged secret put back from the entry being edited: kept env and header values, masked arguments and a masked URL. Null when a kept value no longer exists. */
export function restoreSecrets(draft: McpDraft, original: McpServerFull): McpDraft | null {
  const env = keepPairs(draft.env, original.entries, 'env')
  const headers = keepPairs(draft.headers, original.entries, 'headers')
  if (!env || !headers) return null
  const transport = original.transport
  const args = transport.kind === 'stdio' ? keepArgs(draft.args, transport.args) : draft.args
  const url = transport.kind === 'url' && draft.url.trim() === maskUrl(transport.url) ? transport.url : draft.url
  return { ...draft, env, headers, args, url }
}

export const jsonAgent = (agent: AgentKind): 'claude' | 'gemini' | null => (agent === 'codex' ? null : agent)
