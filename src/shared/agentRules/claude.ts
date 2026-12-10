import type { AgentRule, Matcher } from './types'

// Detection patterns adapted from herdr (Apache-2.0): github.com/herdrdev/herdr,
// distribution/agent-detection/claude.toml. Keep live footers anchored at column zero.
const contains = (text: string): Matcher => ({ contains: text })
const regex = (text: string): Matcher => ({ regex: text, flags: 'im' })
const rule = (id: string, state: AgentRule['state'], priority: number, region: AgentRule['region'], ...matchers: Matcher[]): AgentRule =>
  ({ agent: 'claude', id, state, priority, region, matchers })

export const claudeRules: readonly AgentRule[] = [
  rule('title_working', 'working', 650, 'title', regex('^[\\u2800-\\u28ff\\u25d0-\\u25d3] ')),
  rule('mcp_elicitation', 'blocked', 1090, 'bottomLines(24)',
    regex('^[ \\t]*MCP server ["“].+["”] requests your input\\s*$'),
    regex('^[ \\t]*(?:❯[ \\t]*)?(?:Accept|Decline)\\b'), contains('esc to cancel')),
  rule('dynamic_workflow', 'blocked', 1080, 'afterLastRule', contains('run a dynamic workflow?'), contains('esc to cancel')),
  rule('blocked_form', 'blocked', 1070, 'afterLastRule', contains('esc to cancel'),
    { any: [contains('enter to confirm'), { all: [contains('enter to select'), regex('(?:tab/arrow keys|arrow keys|arrows|↑/↓|↑↓) to navigate')] }] }),
  rule('proceed', 'blocked', 1060, 'afterLastRule', contains('do you want to proceed?'),
    regex('^[ \\t]*(?:❯[ \\t]*)?(?:[1-3]\\.[ \\t]*)?(?:yes|no)\\b')),
  rule('named_form', 'blocked', 1050, 'recent',
    regex('(?:^|\\n)enter\\s+to\\s+(?:confirm|select[^\\n]*)\\s*·\\s*esc\\s+to\\s+cancel\\s*\\n─{3,}[^\\n]*(?:\\n\\s*)*$')),
  rule('live_turn', 'working', 970, 'bottomLines(12)',
    { any: [regex('^[⏸⏵].*esc to interrupt(?:\\s|·|$)'), regex('^[*·✢✳✶✻✽]\\s+\\S.*…(?:\\s+\\(\\d+[smh](?:\\s|·)|\\s*$)')] }),
  rule('background_agents', 'working', 965, 'bottomLines(5)', regex('^[*·✢✶✻✽]\\s+Waiting for [1-9]\\d* background agents? to finish\\s*$')),
  rule('background_mcp', 'working', 965, 'bottomLines(12)',
    // Each row matches one way only (one leading blank, then the rest), and the count never crosses a line, so wide space-padded rows stay linear.
    regex('^[*·✢✶✻✽][ \\t]+\\S[^\\n]*(?:\\n[ \\t][^\\n]*){0,3}·[ \\t]+[1-9]\\d*[ \\t]+MCP[ \\t]+tasks?[ \\t]+still[ \\t]+running[ \\t]*$'),
    { not: { any: [contains('esc to cancel'), contains('waiting for permission'), contains('do you want to proceed?')] } }),
  rule('permission_footer', 'blocked', 700, 'afterLastRule', { any: [contains('waiting for permission'), contains('do you want to allow this connection?'), contains('tab to amend'), contains('ctrl+e to explain'), contains('review your answers'), contains('skip interview and plan immediately')] },
    { not: regex('^❯\\s*$') }),
  rule('prompt_idle', 'idle', 100, 'bottomLines(3)', regex('^❯\\s*$'), { not: contains('esc to cancel') })
]
