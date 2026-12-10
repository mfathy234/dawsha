import type { AgentRule, Matcher } from './types'

// Prompt-boundary, trust and update patterns adapted from herdr (Apache-2.0):
// github.com/herdrdev/herdr/blob/main/distribution/agent-detection/codex.toml.
const c = (contains: string): Matcher => ({ contains })
const r = (regex: string): Matcher => ({ regex, flags: 'im' })
const rule = (id: string, state: AgentRule['state'], priority: number, region: AgentRule['region'], ...matchers: Matcher[]): AgentRule =>
  ({ agent: 'codex', id, state, priority, region, ...(region === 'afterLastRule' ? { anchor: '^›[^\\n]*$' } : {}), matchers })

export const codexRules: readonly AgentRule[] = [
  rule('title_blocked', 'blocked', 1100, 'title', c('Action Required')),
  rule('title_working', 'working', 550, 'title', r('(?:^| )[\\u2800-\\u28ff\\u25d0-\\u25d3](?: |$)')),
  rule('trust_directory', 'blocked', 950, 'recent',
    { any: [r('^> You are in [^\\n]+'), c('Folder access')] },
    { any: [r('Do\\s+you\\s+trust\\s+the\\s+contents\\s+of\\s+this\\s+directory\\?'),
      { all: [c('Trust this folder?'), c('Codex can read, edit, and run files here'), { any: [c('Trust and continue'), c('enter continue')] }] }] }),
  rule('startup_update', 'blocked', 950, 'bottomLines(20)', { any: [
    { all: [c('Update available!'), c('Update now'), r('Skip\\s+until\\s+next\\s+version'), r('Press enter to continue\\s*$')] },
    { all: [r('^\\s*Update\\s+available\\s+·'), r('enter\\s+continue\\s+·\\s+esc\\s+skip\\s*$')] }
  ] }),
  rule('live_blocker', 'blocked', 900, 'afterLastRule', { any: [c('press enter to confirm or esc to cancel'), c('enter to submit answer'), c('enter to submit all'), c('allow command?'), { all: [c('All Results'), c('Filesystem Only'), c('Plugins')] }] }),
  rule('weak_blocker', 'blocked', 600, 'afterLastRule', { any: [c('[y/n]'), c('yes (y)'),
    { all: [{ any: [c('do you want to'), c('would you like to')] }, { any: [c('yes'), c('❯')] }] }] }),
  rule('screen_working', 'working', 500, 'bottomLines(12)',
    r('^(?:[•◦]\\s+)?[^\\s›•◦■✗✓─][^\\n]* \\((?:[0-9]+[hm] )*[0-9]+s(?: • [^\\n]+? to interrupt)?\\)(?: · [^\\n]*)?(?:\\n(?:[ \\t]+\\S[^\\n]*|›[^\\n]*|•[ \\t]+(?:Queued follow-up inputs|Messages to be submitted)[^\\n]*|[ \\t]*(?=\\n|(?![\\s\\S]))))*(?![\\s\\S])'),
    { not: c('Reconnect failed') }),
  rule('prompt_idle', 'idle', 100, 'bottomLines(3)', r('^›\\s*$'))
]
