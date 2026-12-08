import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { validateRuleOverrides } from '../shared/agentRules/engine'
import type { AgentRule } from '../shared/agentRules/types'

const cache = new Map<string, readonly AgentRule[]>()

/** A malformed local override never replaces the shipped detection rules. */
export function loadAgentRules(userData: string, warn: (message: string) => void = console.warn): AgentRule[] {
  const path = join(userData, 'agent-rules.json')
  try {
    const text = readFileSync(path, 'utf8')
    if (Buffer.byteLength(text) > 128 * 1024) throw new Error('file exceeds 128 KB')
    return validateRuleOverrides(JSON.parse(text))
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'ENOENT') warn(`Agent rules in ${path} ignored: ${error instanceof Error ? error.message : String(error)}`)
    return []
  }
}

export function agentRuleOverrides(userData: string): readonly AgentRule[] {
  if (!cache.has(userData)) cache.set(userData, loadAgentRules(userData))
  return cache.get(userData) ?? []
}
