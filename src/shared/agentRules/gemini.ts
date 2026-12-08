import type { AgentRule } from './types'

// Approval and cancel footer patterns adapted from herdr (Apache-2.0):
// github.com/herdrdev/herdr/blob/main/distribution/agent-detection/gemini.toml.
export const geminiRules: readonly AgentRule[] = [
  { agent: 'gemini', id: 'apply_or_allow', state: 'blocked', priority: 300, region: 'bottomLines(24)', matchers: [{ any: [
    { contains: '│ Apply this change' }, { contains: '│ Allow execution' },
    { all: [{ contains: 'yes' }, { any: [{ contains: 'waiting for user confirmation' }, { contains: 'do you want to proceed?' }, { contains: '│ Do you want to proceed' }] }] },
    { regex: '^\\s*❯.*(?:yes|allow)', flags: 'im' }
  ] }] },
  { agent: 'gemini', id: 'cancel_working', state: 'working', priority: 100, region: 'bottomLines(12)', matchers: [{ contains: 'esc to cancel' }] }
]
