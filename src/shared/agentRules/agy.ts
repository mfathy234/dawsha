import type { AgentRule, Matcher } from './types'

const contains = (text: string): Matcher => ({ contains: text })
const regex = (text: string): Matcher => ({ regex: text, flags: 'im' })
const rule = (id: string, state: AgentRule['state'], priority: number, region: AgentRule['region'], ...matchers: Matcher[]): AgentRule =>
  ({ agent: 'agy', id, state, priority, region, matchers })

export const agyRules: readonly AgentRule[] = [
  rule('trust_folder', 'blocked', 950, 'recent', contains('Do you trust the contents of this project?'), regex('^\\s*>?\\s*Yes, I trust this folder')),
  rule('approval', 'blocked', 900, 'bottomLines(18)',
    { any: [contains('Run this command?'), contains('Allow access to this URL?'), contains('Allow calling this tool?'), contains('Allow creation of this file?'), contains('needs tool confirmation')] },
    regex('^\\s*>?\\s*(?:Yes, allow|No, deny)')),
  rule('live_turn', 'working', 600, 'bottomLines(8)', regex('esc to interrupt|esc to cancel'),
    { not: regex('^\\s*>?\\s*(?:Yes, allow|No, deny)') }),
  rule('prompt_idle', 'idle', 100, 'bottomLines(4)', contains('? for shortcuts'), { not: regex('esc to interrupt|esc to cancel') })
]
