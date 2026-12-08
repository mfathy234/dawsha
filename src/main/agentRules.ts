import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { builtInRuleCount, validateRuleOverrides } from '../shared/agentRules/engine'
import type { AgentRule, AgentRulesInfo } from '../shared/agentRules/types'

const MAX_BYTES = 128 * 1024
const cache = new Map<string, readonly AgentRule[]>()

export const agentRulesPath = (userData: string): string => join(userData, 'agent-rules.json')

/** Full-line // comments are allowed so the template can explain itself; JSON proper has none. */
export const stripLineComments = (text: string): string => text.split('\n').filter(line => !line.trimStart().startsWith('//')).join('\n')

const TEMPLATE = `// Dawsha agent rules: your rules are checked before the built-in ones and win when the id matches.
// Fix a wrong state by adding a rule here, then press Reload in Settings > Agent status.
// Lines that start with // are ignored.
//
// state: "blocked" (Needs you), "working" or "idle". priority: higher wins.
// region: "title", "recent", "afterLastRule" or "bottomLines(12)".
// matchers: every matcher must match. Each is { "contains": "text" } or { "regex": "pattern", "flags": "i" },
// and may nest "all", "any" or "not".
//
// Example (remove the // to use it):
// { "rules": [ { "agent": "claude", "id": "my-approval", "state": "blocked", "priority": 2000,
//     "region": "bottomLines(12)", "matchers": [ { "contains": "Approve this plan" } ] } ] }
{ "rules": [] }
`

function parseFile(path: string): AgentRule[] {
  const text = readFileSync(path, 'utf8')
  if (Buffer.byteLength(text) > MAX_BYTES) throw new Error('file exceeds 128 KB')
  return validateRuleOverrides(JSON.parse(stripLineComments(text)))
}

/** A malformed local override never replaces the shipped detection rules. */
export function loadAgentRules(userData: string, warn: (message: string) => void = console.warn): AgentRule[] {
  const path = agentRulesPath(userData)
  try {
    return parseFile(path)
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'ENOENT') warn(`Agent rules in ${path} ignored: ${error instanceof Error ? error.message : String(error)}`)
    return []
  }
}

export function agentRuleOverrides(userData: string): readonly AgentRule[] {
  if (!cache.has(userData)) cache.set(userData, loadAgentRules(userData))
  return cache.get(userData) ?? []
}

/** Creates the file with a commented template when it is missing; an existing file is left alone. */
export function ensureAgentRulesFile(userData: string): string {
  const path = agentRulesPath(userData)
  if (!existsSync(path)) {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, TEMPLATE, { flag: 'wx' })
  }
  return path
}

export function inspectAgentRules(userData: string): AgentRulesInfo {
  const path = agentRulesPath(userData)
  const base = { path, builtIn: builtInRuleCount(), exists: existsSync(path) }
  if (!base.exists) return { ...base, loaded: 0, errors: [] }
  try {
    return { ...base, loaded: parseFile(path).length, errors: [] }
  } catch (error) {
    return { ...base, loaded: 0, errors: [error instanceof Error ? error.message : String(error)] }
  }
}

/** Re-reads the file. A bad file keeps the last good rules in use, as the settings card promises. */
export function reloadAgentRules(userData: string): { info: AgentRulesInfo; rules: readonly AgentRule[] } {
  const info = inspectAgentRules(userData)
  if (info.errors.length === 0) cache.set(userData, loadAgentRules(userData))
  return { info, rules: agentRuleOverrides(userData) }
}
