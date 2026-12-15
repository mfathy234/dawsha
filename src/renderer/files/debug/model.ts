import type { AppStatus, RunApp, RunConfig, SourceBreakpoint, VariableInfo } from '../../../shared/debug'

const LIVE: readonly AppStatus[] = ['building', 'starting', 'running', 'stopping']
const SHOWN: readonly AppStatus[] = [...LIVE, 'failed']
const ANSI = /\u001b\[[0-9;?]*[ -/]*[@-~]/g

export const isLive = (app: Pick<RunApp, 'status'>): boolean => LIVE.includes(app.status)

export const liveApps = (apps: readonly RunApp[], folder: string | null): RunApp[] =>
  apps.filter((app) => app.folder === folder && isLive(app)).sort((a, b) => a.startedAt - b.startedAt)

/** Apps that keep an output tab: the live ones and a launch that failed (its output says why). */
export const tabApps = (apps: readonly RunApp[], folder: string | null): RunApp[] =>
  apps.filter((app) => app.folder === folder && SHOWN.includes(app.status)).sort((a, b) => a.startedAt - b.startedAt).slice(-8)

export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const seconds = String(total % 60).padStart(2, '0')
  const minutes = Math.floor(total / 60) % 60
  const hours = Math.floor(total / 3600)
  return hours > 0 ? `${hours}:${String(minutes).padStart(2, '0')}:${seconds}` : `${String(minutes).padStart(2, '0')}:${seconds}`
}

export interface ConfigGroup {
  group: string
  items: RunConfig[]
}

/** The dropdown's groups in the order they first appear; saved configurations come last. */
export function groupConfigs(configs: readonly RunConfig[]): ConfigGroup[] {
  const groups: ConfigGroup[] = []
  for (const config of configs) {
    const found = groups.find((entry) => entry.group === config.group)
    if (found) found.items = [...found.items, config]
    else groups.push({ group: config.group, items: [config] })
  }
  const custom = groups.filter((entry) => entry.items.every((item) => item.kind === 'custom'))
  return [...groups.filter((entry) => !custom.includes(entry)), ...custom]
}

export const chosenConfig = (configs: readonly RunConfig[], selected: string | null): RunConfig | null =>
  configs.find((config) => config.id === selected) ?? configs[0] ?? null

export const portOfUrl = (url: string | undefined): number | null => {
  const match = /:(\d{2,5})(?:[/?#]|$)/.exec(url ?? '')
  return match ? Number(match[1]) : null
}

export const nextPort = (port: number): number => (port >= 65535 ? 1024 : port + 1)

export const stripAnsi = (text: string): string => text.replace(ANSI, '')

/** A list with the breakpoint on `line` added, or removed when it is already there. */
export function toggleBreakpoint(list: readonly SourceBreakpoint[], line: number): SourceBreakpoint[] {
  return list.some((item) => item.line === line)
    ? list.filter((item) => item.line !== line)
    : [...list, { line, enabled: true }].sort((a, b) => a.line - b.line)
}

export const patchBreakpoint = (list: readonly SourceBreakpoint[], line: number, patch: Partial<SourceBreakpoint>): SourceBreakpoint[] =>
  list.map((item) => (item.line === line ? { ...item, ...patch } : item))

export type BreakpointDecoration = 'breakpoint' | 'breakpoint-disabled' | 'breakpoint-condition' | 'logpoint'

export const breakpointKind = (item: SourceBreakpoint): BreakpointDecoration =>
  !item.enabled ? 'breakpoint-disabled' : item.logMessage ? 'logpoint' : item.condition || item.hitCondition ? 'breakpoint-condition' : 'breakpoint'

export function breakpointHover(item: SourceBreakpoint): string {
  if (item.logMessage) return `Logpoint: ${item.logMessage}`
  const parts = [item.condition ? `when ${item.condition}` : '', item.hitCondition ? `hit count ${item.hitCondition}` : ''].filter(Boolean)
  return parts.length ? `Breakpoint ${parts.join(', ')}` : 'Breakpoint'
}

const WORD = /[A-Za-z_$][\w$]*/g
const SHOWN_VALUE = 40

const shortValue = (value: string): string => {
  const one = value.replace(/\s+/g, ' ').trim()
  return one.length > SHOWN_VALUE ? `${one.slice(0, SHOWN_VALUE - 1)}…` : one
}

export interface InlineValue {
  line: number
  after: string
}

/** For each line up to the one it stopped on: the locals named there, as ` name = value`. At most 100 locals count. */
export function inlineValues(lines: ReadonlyArray<{ line: number; text: string }>, locals: readonly VariableInfo[], stoppedLine: number): InlineValue[] {
  const byName = new Map(locals.slice(0, 100).map((item) => [item.name, item.value]))
  if (!byName.size) return []
  const result: InlineValue[] = []
  for (const { line, text } of lines) {
    if (line > stoppedLine) continue
    const seen: string[] = []
    for (const word of text.match(WORD) ?? []) if (byName.has(word) && !seen.includes(word)) seen.push(word)
    if (seen.length) result.push({ line, after: `  ${seen.map((name) => `${name} = ${shortValue(byName.get(name)!)}`).join(', ')}` })
  }
  return result
}

export const parseEnv = (text: string): Record<string, string> => {
  const env: Record<string, string> = {}
  for (const line of text.split(/\r?\n/)) {
    const at = line.indexOf('=')
    const key = at > 0 ? line.slice(0, at).trim() : ''
    if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) env[key] = line.slice(at + 1)
  }
  return env
}

export const envText = (env: Record<string, string>): string => Object.entries(env).map(([key, value]) => `${key}=${value}`).join('\n')
