import { claudeRules } from './claude'
import { codexRules } from './codex'
import { geminiRules } from './gemini'
import type { AgentRule, Detection, DetectionEvidence, DetectionOptions, DetectionScreen, Matcher } from './types'
import type { TabAgent } from '../types'
export { validateRuleOverrides } from './validation'

const RULES = [...claudeRules, ...codexRules, ...geminiRules]
const ANSI = /\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g

function regionText(rule: AgentRule, screen: DetectionScreen): string {
  if (rule.region === 'title') return screen.title ?? ''
  // Trailing spaces carry no meaning and make `\s*` rules backtrack for seconds on padded rows.
  const lines = screen.text.replace(ANSI, '').replace(/\r/g, '').split('\n').map(line => line.trimEnd())
  if (rule.region.startsWith('bottomLines(')) {
    const count = Number(rule.region.slice(12, -1))
    return lines.filter(line => line.trim() !== '').slice(-count).join('\n')
  }
  if (rule.region === 'afterLastRule') {
    const anchor = new RegExp(rule.anchor ?? '^[─━╌-]{3,}[^\\n]*$', 'm')
    const last = lines.findLastIndex(line => anchor.test(line))
    return lines.slice(last + 1).join('\n')
  }
  return lines.join('\n')
}

function matches(matcher: Matcher, text: string): boolean {
  if (matcher.contains !== undefined && !text.toLowerCase().includes(matcher.contains.toLowerCase())) return false
  if (matcher.regex !== undefined && !new RegExp(matcher.regex, matcher.flags ?? 'im').test(text)) return false
  if (matcher.all && !matcher.all.every(child => matches(child, text))) return false
  if (matcher.any && !matcher.any.some(child => matches(child, text))) return false
  if (matcher.not && matches(matcher.not, text)) return false
  return true
}

export const builtInRuleCount = (): number => RULES.length

export const legacyRule = (agent: AgentRule['agent']): AgentRule => ({
  agent, id: 'legacy_permission', state: 'blocked', priority: 800, region: 'bottomLines(18)',
  matchers: [{ regex: '\\b1\\.\\s+Yes\\b', flags: '' }, { any: [{ regex: '\\b\\d\\.\\s+No\\b', flags: '' }, { regex: 'Do you want to|Esc to cancel', flags: 'i' }] }]
})

function activeRules(agent: AgentRule['agent'], options: DetectionOptions): AgentRule[] {
  const legacy = legacyRule(agent)
  const boundedLegacy = agent === 'codex' && options.enhanced !== false ? { ...legacy, region: 'afterLastRule' as const, anchor: '^›[^\\n]*$' } : legacy
  const base = [boundedLegacy, ...RULES.filter(rule => rule.agent === agent && (options.enhanced !== false || (rule.region === 'title' && rule.state === 'working')))]
  const overrides = (options.enhanced === false ? [] : options.overrides ?? []).filter(rule => rule.agent === agent)
  const merged = [...base.filter(rule => !overrides.some(override => override.id === rule.id)), ...overrides]
  return merged.filter(rule => !(rule.region === 'title' && (rule.state === 'working' ? options.titleSpinner === false : options.enhanced === false)))
    .sort((a, b) => b.priority - a.priority)
}

function leaves(matcher: Matcher): Matcher[] {
  const children = [...(matcher.all ?? []), ...(matcher.any ?? [])]
  return children.length ? children.flatMap(leaves) : [matcher]
}

const EVIDENCE_LINES = 8

function evidenceOf(rule: AgentRule, text: string): DetectionEvidence {
  const lines = text.split('\n').filter(line => line.trim() !== '').slice(-EVIDENCE_LINES)
  const wanted = rule.matchers.flatMap(leaves).filter(leaf => leaf.contains !== undefined || leaf.regex !== undefined)
  const highlight = lines.findIndex(line => wanted.some(leaf => matches(leaf, line)))
  return { lines, highlight }
}

/** Returns the winning rule and evidence without altering the caller's screen or rules. */
export function explainDetection(agent: TabAgent, input: string | DetectionScreen, options: DetectionOptions = {}): Detection | null {
  if (agent === 'shell') return null
  const screen = typeof input === 'string' ? { text: input } : input
  for (const rule of activeRules(agent, options)) {
    const text = regionText(rule, { ...screen, text: screen.text.slice(-24_000) })
    if (!rule.matchers.every(matcher => matches(matcher, text))) continue
    return { state: rule.state, ruleId: `${agent}.${rule.id}`, region: rule.region,
      why: `${rule.matchers.length} matcher(s) matched ${rule.region}: ${JSON.stringify(rule.matchers)}`,
      evidence: evidenceOf(rule, text) }
  }
  return null
}
