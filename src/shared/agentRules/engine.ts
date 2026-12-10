import { claudeRules } from './claude'
import { codexRules } from './codex'
import { geminiRules } from './gemini'
import type { AgentRule, Detection, DetectionEvidence, DetectionOptions, DetectionScreen, Matcher } from './types'
import type { TabAgent } from '../types'
export { validateRuleOverrides } from './validation'

const RULES = [...claudeRules, ...codexRules, ...geminiRules]
const ANSI = /\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g

const MAX_LINE_CHARS = 500
const MAX_REGION_CHARS = 8_000
const MAX_SCREEN_CHARS = 24_000
const MEMO_SIZE = 64
const RULE_BUDGET_MS = 100

const regexes = new Map<string, RegExp>()
function compiled(source: string, flags: string): RegExp {
  const key = `${flags}/${source}`
  let regex = regexes.get(key)
  if (!regex) {
    regex = new RegExp(source, flags)
    regexes.set(key, regex)
  }
  return regex
}

function screenLines(text: string): string[] {
  // Trailing spaces carry no meaning and make `\s*` rules backtrack for seconds on padded rows.
  return text.replace(ANSI, '').replace(/\r/g, '').split('\n').map(line => line.trimEnd().slice(0, MAX_LINE_CHARS))
}

function regionText(rule: AgentRule, title: string, lines: () => string[]): string {
  if (rule.region === 'title') return title
  const all = lines()
  if (rule.region.startsWith('bottomLines(')) {
    const count = Number(rule.region.slice(12, -1))
    return all.filter(line => line.trim() !== '').slice(-count).join('\n').slice(-MAX_REGION_CHARS)
  }
  if (rule.region === 'afterLastRule') {
    const anchor = compiled(rule.anchor ?? '^[─━╌-]{3,}[^\\n]*$', 'm')
    const last = all.findLastIndex(line => anchor.test(line))
    return all.slice(last + 1).join('\n').slice(-MAX_REGION_CHARS)
  }
  return all.join('\n').slice(-MAX_REGION_CHARS)
}

function matches(matcher: Matcher, text: string): boolean {
  if (matcher.contains !== undefined && !text.toLowerCase().includes(matcher.contains.toLowerCase())) return false
  if (matcher.regex !== undefined && !compiled(matcher.regex, matcher.flags ?? 'im').test(text)) return false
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

function buildRules(agent: AgentRule['agent'], options: DetectionOptions): AgentRule[] {
  const legacy = legacyRule(agent)
  const boundedLegacy = agent === 'codex' && options.enhanced !== false ? { ...legacy, region: 'afterLastRule' as const, anchor: '^›[^\\n]*$' } : legacy
  const base = [boundedLegacy, ...RULES.filter(rule => rule.agent === agent && (options.enhanced !== false || (rule.region === 'title' && rule.state === 'working')))]
  const overrides = (options.enhanced === false ? [] : options.overrides ?? []).filter(rule => rule.agent === agent)
  const merged = [...base.filter(rule => !overrides.some(override => override.id === rule.id)), ...overrides]
  return merged.filter(rule => !(rule.region === 'title' && (rule.state === 'working' ? options.titleSpinner === false : options.enhanced === false)))
    .sort((a, b) => b.priority - a.priority)
}

const ruleSets = new Map<string, AgentRule[]>()
const overrideSets = new WeakMap<readonly AgentRule[], Map<string, AgentRule[]>>()
const overrideIds = new WeakMap<readonly AgentRule[], number>()
let nextOverrideId = 0

function activeRules(agent: AgentRule['agent'], options: DetectionOptions): AgentRule[] {
  const key = `${agent}|${options.enhanced}|${options.titleSpinner}`
  const overrides = options.overrides
  if (!overrides || overrides.length === 0 || options.enhanced === false) {
    let rules = ruleSets.get(key)
    if (!rules) ruleSets.set(key, rules = buildRules(agent, options))
    return rules
  }
  let byKey = overrideSets.get(overrides)
  if (!byKey) overrideSets.set(overrides, byKey = new Map())
  let rules = byKey.get(key)
  if (!rules) byKey.set(key, rules = buildRules(agent, options))
  return rules
}

function memoKey(agent: TabAgent, screen: DetectionScreen, options: DetectionOptions): string {
  const overrides = options.overrides
  let id = 0
  if (overrides && overrides.length > 0) {
    id = overrideIds.get(overrides) ?? ++nextOverrideId
    overrideIds.set(overrides, id)
  }
  return `${agent}|${options.enhanced}|${options.titleSpinner}|${id}|${screen.title ?? ''}\u0000${screen.text}`
}

const memo = new Map<string, Detection | null>()
const disabledRules = new Set<string>()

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
  const text = screen.text.slice(-MAX_SCREEN_CHARS)
  const key = memoKey(agent, { ...screen, text }, options)
  if (memo.has(key)) {
    const hit = memo.get(key) ?? null
    memo.delete(key)
    memo.set(key, hit)
    return hit
  }
  const result = detect(agent, { ...screen, text }, options)
  memo.set(key, result)
  if (memo.size > MEMO_SIZE) memo.delete(memo.keys().next().value as string)
  return result
}

function detect(agent: AgentRule['agent'], screen: DetectionScreen, options: DetectionOptions): Detection | null {
  let cached: string[] | undefined
  const lines = (): string[] => cached ??= screenLines(screen.text)
  for (const rule of activeRules(agent, options)) {
    const ruleKey = `${agent}.${rule.id}`
    if (disabledRules.has(ruleKey)) continue
    const started = performance.now()
    const text = regionText(rule, screen.title ?? '', lines)
    const matched = rule.matchers.every(matcher => matches(matcher, text))
    const elapsed = performance.now() - started
    if (elapsed > RULE_BUDGET_MS) {
      disabledRules.add(ruleKey)
      console.warn(`Agent rule ${ruleKey} took ${Math.round(elapsed)} ms and is disabled for this session`)
      continue
    }
    if (!matched) continue
    return { state: rule.state, ruleId: ruleKey, region: rule.region,
      why: `${rule.matchers.length} matcher(s) matched ${rule.region}: ${JSON.stringify(rule.matchers)}`,
      evidence: evidenceOf(rule, text) }
  }
  return null
}
