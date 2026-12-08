import type { AgentKind } from '../types'

export type RuleState = 'blocked' | 'working' | 'idle'
export type RuleRegion = 'title' | 'recent' | 'afterLastRule' | `bottomLines(${number})`

export interface Matcher {
  contains?: string
  regex?: string
  flags?: string
  all?: readonly Matcher[]
  any?: readonly Matcher[]
  not?: Matcher
}

export interface AgentRule {
  agent: AgentKind
  id: string
  state: RuleState
  priority: number
  region: RuleRegion
  /** A live boundary such as Codex's last prompt. Defaults to a horizontal divider. */
  anchor?: string
  matchers: readonly Matcher[]
}

export interface DetectionScreen { text: string; title?: string }
export interface DetectionOptions {
  enhanced?: boolean
  titleSpinner?: boolean
  overrides?: readonly AgentRule[]
}
export interface DetectionEvidence {
  lines: string[]
  /** Index into lines of the first line a matcher found, or -1 when the match spans the region. */
  highlight: number
}
export interface Detection {
  state: RuleState
  ruleId: string
  region: RuleRegion
  why: string
  evidence?: DetectionEvidence
}

export interface AgentRulesInfo {
  path: string
  exists: boolean
  builtIn: number
  loaded: number
  errors: string[]
}
