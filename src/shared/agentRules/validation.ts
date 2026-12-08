import { isAgent } from '../agents'
import type { AgentRule, Matcher } from './types'

type Raw = Record<string, unknown>
const record = (value: unknown): value is Raw => typeof value === 'object' && value !== null && !Array.isArray(value)
const fail = (path: string, message: string): never => { throw new Error(`agent-rules.json ${path}: ${message}`) }

function regex(value: unknown, flags: unknown, path: string): void {
  if (typeof value !== 'string' || value.length === 0 || value.length > 1000) fail(path, 'regex must be 1–1000 characters')
  if (flags !== undefined && (typeof flags !== 'string' || !/^[imsu]*$/.test(flags))) fail(path, 'regex flags must use i, m, s or u')
  try { new RegExp(value as string, flags as string | undefined) } catch (error) { fail(path, `invalid regex: ${String(error)}`) }
}

function matcher(value: unknown, path: string, depth = 0): Matcher {
  if (!record(value) || depth > 6) return fail(path, 'matcher must be an object nested at most six levels')
  const keys = Object.keys(value)
  if (!keys.length || keys.some(key => !['contains', 'regex', 'flags', 'all', 'any', 'not'].includes(key))) fail(path, 'unknown or empty matcher')
  if (value.contains !== undefined && (typeof value.contains !== 'string' || !value.contains || value.contains.length > 1000)) fail(path, 'contains must be 1–1000 characters')
  if (value.regex !== undefined) regex(value.regex, value.flags, `${path}.regex`)
  else if (value.flags !== undefined) fail(path, 'flags require a regex')
  for (const key of ['all', 'any'] as const) {
    if (value[key] === undefined) continue
    const children = value[key]
    if (!Array.isArray(children) || !children.length || children.length > 20) fail(path, `${key} must have 1–20 matchers`)
    ;(children as unknown[]).forEach((child, index) => matcher(child, `${path}.${key}[${index}]`, depth + 1))
  }
  if (value.not !== undefined) matcher(value.not, `${path}.not`, depth + 1)
  return structuredClone(value) as Matcher
}

function rule(value: unknown, index: number): AgentRule {
  const path = `rules[${index}]`
  if (!record(value) || !isAgent(value.agent)) return fail(path, 'agent must be claude, codex or gemini')
  if (typeof value.id !== 'string' || !/^[a-zA-Z0-9_.-]{1,100}$/.test(value.id)) fail(path, 'id must be 1–100 letters, numbers, dots, dashes or underscores')
  if (!['blocked', 'working', 'idle'].includes(String(value.state))) fail(path, 'state must be blocked, working or idle')
  if (typeof value.priority !== 'number' || !Number.isSafeInteger(value.priority)) fail(path, 'priority must be an integer')
  if (typeof value.region !== 'string' || !/^(?:title|recent|afterLastRule|bottomLines\([1-9]\d{0,2}\))$/.test(value.region)) fail(path, 'region must be title, recent, afterLastRule or bottomLines(1–999)')
  if (value.anchor !== undefined) regex(value.anchor, 'm', `${path}.anchor`)
  if (Object.keys(value).some(key => !['agent', 'id', 'state', 'priority', 'region', 'anchor', 'matchers'].includes(key))) fail(path, 'unknown rule field')
  if (!Array.isArray(value.matchers) || !value.matchers.length || value.matchers.length > 20) fail(path, 'matchers must have 1–20 entries')
  return { ...value, matchers: (value.matchers as unknown[]).map((child, i) => matcher(child, `${path}.matchers[${i}]`)) } as unknown as AgentRule
}

export function validateRuleOverrides(value: unknown): AgentRule[] {
  if (!record(value) || !Array.isArray(value.rules) || value.rules.length > 100) return fail('rules', 'must be a list of at most 100 rules')
  if (Object.keys(value).some(key => key !== 'rules')) fail('rules', 'unknown top-level field')
  const rules = value.rules.map(rule)
  const ids = rules.map(item => `${item.agent}.${item.id}`)
  if (new Set(ids).size !== ids.length) fail('rules', 'duplicate agent/id')
  return rules
}
