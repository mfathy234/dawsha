/**
 * Claude Code switches that live in the `env` object of ~/.claude/settings.json. Each one is a row of FEATURES;
 * add a row to offer another. The reading and merging here is pure, so the file handling stays small.
 */
export interface AgentFeature {
  id: string
  /** The environment variable Claude Code reads. */
  env: string
  label: string
  description: string
}

export const FEATURES: readonly AgentFeature[] = [
  {
    id: 'todo-tools',
    env: 'CLAUDE_CODE_ENABLE_TODO_TOOLS',
    label: 'To-do tools',
    description: 'Lets Claude keep a to-do list while it works. The In this chat to-do card shows it.'
  },
  {
    id: 'tasks',
    env: 'CLAUDE_CODE_ENABLE_TASKS',
    label: 'Task tools',
    description: 'Lets Claude create and update tasks. Needed with the to-do tools for a full list.'
  }
]

export const FEATURE_ON_VALUE = '1'

export interface FeatureState {
  id: string
  on: boolean
}

export type FeaturesResult =
  | { ok: true; states: FeatureState[]; file: string }
  | { ok: false; error: string; file: string }

export interface FeatureSetRequest {
  id: string
  on: boolean
}

export interface AgentFeaturesApi {
  list(): Promise<FeaturesResult>
  set(request: FeatureSetRequest): Promise<FeaturesResult>
}

export const AGENT_FEATURES_IPC = {
  list: 'agentFeatures:list',
  set: 'agentFeatures:set'
} as const

export const AGENT_FEATURES_TEXT = {
  lede: 'Switches for Claude Code that its settings file does not document. Changes apply to new Claude sessions, not ones already open.',
  invalid: 'Claude Code settings.json is not valid JSON, so Dawsha did not change it. Fix the file, then try again.',
  notObject: 'Claude Code settings.json is not a JSON object, so Dawsha did not change it.',
  badEnv: 'The "env" entry in Claude Code settings.json is not an object, so Dawsha did not change it.',
  unreadable: 'Claude Code settings.json could not be read.',
  unsaved: 'Claude Code settings.json could not be saved. Nothing was changed.',
  unknown: 'That switch is not known.',
  badRequest: 'That request was not valid.'
} as const

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)

export const featureById = (id: unknown): AgentFeature | undefined => FEATURES.find((feature) => feature.id === id)

const isOn = (value: unknown): boolean => value === FEATURE_ON_VALUE || value === 1 || value === true || (typeof value === 'string' && value.toLowerCase() === 'true')

export type ParsedSettings = { ok: true; root: Record<string, unknown>; env: Record<string, unknown> } | { ok: false; error: string }

/** Parses the file text, refusing anything but an object whose `env`, if present, is an object. Empty text counts as an empty file. */
export function parseClaudeSettings(text: string): ParsedSettings {
  if (text.trim() === '') return { ok: true, root: {}, env: {} }
  let data: unknown
  try {
    data = JSON.parse(text.charCodeAt(0) === 0xfeff ? text.slice(1) : text)
  } catch {
    return { ok: false, error: AGENT_FEATURES_TEXT.invalid }
  }
  if (!isRecord(data)) return { ok: false, error: AGENT_FEATURES_TEXT.notObject }
  if (data.env !== undefined && !isRecord(data.env)) return { ok: false, error: AGENT_FEATURES_TEXT.badEnv }
  return { ok: true, root: data, env: isRecord(data.env) ? data.env : {} }
}

export function featureStates(env: Readonly<Record<string, unknown>>): FeatureState[] {
  return FEATURES.map((feature) => ({ id: feature.id, on: isOn(env[feature.env]) }))
}

export type MergeResult = { ok: true; text: string } | { ok: false; error: string }

/** The file text with one switch turned on or off. Every other key stays, in its place; turning off removes only that key. */
export function mergeFeature(text: string, feature: AgentFeature, on: boolean): MergeResult {
  const parsed = parseClaudeSettings(text)
  if (!parsed.ok) return parsed
  const { [feature.env]: _removed, ...rest } = parsed.env
  const env = on ? { ...parsed.env, [feature.env]: FEATURE_ON_VALUE } : rest
  const hadEnv = parsed.root.env !== undefined
  const root = on || hadEnv ? { ...parsed.root, env } : parsed.root
  return { ok: true, text: `${JSON.stringify(root, null, 2)}\n` }
}

/** A request from the page, checked field by field. */
export function validFeatureRequest(raw: unknown): { feature: AgentFeature; on: boolean } | null {
  if (!isRecord(raw) || typeof raw.on !== 'boolean') return null
  const feature = featureById(raw.id)
  return feature ? { feature, on: raw.on } : null
}

/** On when every switch is on, off when one is off, null when the file could not be read. */
export function todoToolsState(result: FeaturesResult): boolean | null {
  if (!result.ok) return null
  return FEATURES.every((feature) => result.states.some((state) => state.id === feature.id && state.on))
}
