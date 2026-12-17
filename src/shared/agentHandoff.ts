import type { HeapDiff } from './gcdumpReport'
import { maskSecretsFull } from './maskSecrets'
import type { FlameData } from './speedscope'
import type { LogRow } from './serviceLogs'

export const HANDOFF_LOG_LINES = 40
export const HANDOFF_LINE_CHARS = 400
export const HANDOFF_COLUMNS = 80
export const HANDOFF_ROWS = 12
export const HANDOFF_NOTE_CHARS = 1200

const clip = (text: string, max: number): string => (text.length > max ? `${text.slice(0, max - 1)}…` : text)
const oneLine = (text: string): string => text.replace(/\s+/g, ' ').trim()
const safeLine = (text: string): string => clip(maskSecretsFull(clip(text.replace(/\x1b\[[0-9;]*m/g, '').trimEnd(), HANDOFF_LINE_CHARS)), HANDOFF_LINE_CHARS)

/** The last `max` non-empty lines, with colour codes removed and secrets masked. */
export function tailLines(lines: readonly string[], max = HANDOFF_LOG_LINES): string[] {
  return lines.map(safeLine).filter((line) => line.trim() !== '').slice(-max)
}

const fence = (lines: readonly string[]): string => ['```', ...lines, '```'].join('\n')

export interface ServiceDebugInput {
  service: string
  port?: number
  container?: string
  project?: string
  request?: { method: string; path: string; status: number; ms?: number }
  logs: readonly string[]
}

export function formatServiceDebugPrompt(input: ServiceDebugInput): string {
  const target = input.container ? `the container ${input.container}` : `the service ${input.service}${input.port ? ` on port ${input.port}` : ''}`
  const out: string[] = [`Help me debug ${target}${input.project ? ` in ${input.project}` : ''}.`]
  if (input.request) {
    const { method, path, status, ms } = input.request
    out.push('', `Request: ${method} ${clip(oneLine(path), 300)} returned ${status}${ms !== undefined ? ` in ${Math.round(ms)} ms` : ''}.`)
  }
  const logs = tailLines(input.logs)
  if (logs.length > 0) out.push('', `Last ${logs.length} log ${logs.length === 1 ? 'line' : 'lines'} (secrets masked):`, fence(logs))
  out.push('', 'Find the likely cause in this project, point to the code involved, and suggest a fix.')
  return `${out.join('\n')}\n`
}

export interface DbSchemaInput {
  engine: string
  database?: string
  schema?: string
  table: string
  columns: ReadonlyArray<{ name: string; type: string; nullable: boolean; primary: boolean }>
  note?: string
}

export function formatDbSchemaPrompt(input: DbSchemaInput): string {
  const where = [input.database, input.schema].filter((part) => part && part !== '').join('.')
  const qualified = where ? `${where}.${input.table}` : input.table
  const shown = input.columns.slice(0, HANDOFF_COLUMNS)
  const rows = shown.map((column) => `- ${column.name}: ${column.type}${column.primary ? ', primary key' : ''}${column.nullable ? ', nullable' : ', not null'}`)
  const more = input.columns.length - shown.length
  const out: string[] = [`Help me with the ${input.engine} table ${qualified}.`, '', `Columns (${input.columns.length}):`, ...rows]
  if (more > 0) out.push(`- … and ${more} more`)
  const note = input.note ? clip(maskSecretsFull(input.note.trim()), HANDOFF_NOTE_CHARS) : ''
  if (note) out.push('', 'Context:', fence(note.split('\n')))
  out.push('', 'Review this schema against the code in this project: which entities, queries or migrations use it, and what should change or be indexed?')
  return `${out.join('\n')}\n`
}

export interface CpuHotspot { name: string; selfPercent: number; totalPercent: number; source?: string }
export interface HeapGrowth { type: string; sizeDelta: number; countDelta: number }

export type ProfilerInput =
  | { kind: 'cpu'; target: string; hotspots: readonly CpuHotspot[] }
  | { kind: 'heap'; target: string; growth: readonly HeapGrowth[]; totalDelta?: number }

const pct = (value: number): string => `${value.toFixed(1)}%`
const signedNumber = (value: number): string => `${value > 0 ? '+' : value < 0 ? '-' : ''}${Math.abs(value).toLocaleString('en-US')}`
export function formatBytesDelta(bytes: number): string {
  const abs = Math.abs(bytes)
  const text = abs >= 1048576 ? `${(abs / 1048576).toFixed(1)} MB` : abs >= 1024 ? `${(abs / 1024).toFixed(1)} KB` : `${abs} B`
  return `${bytes > 0 ? '+' : bytes < 0 ? '-' : ''}${text}`
}

export function formatProfilerPrompt(input: ProfilerInput): string {
  if (input.kind === 'cpu') {
    const top = input.hotspots.slice(0, HANDOFF_ROWS)
    const rows = top.map((spot, index) => `${index + 1}. ${clip(spot.name, 200)}: self ${pct(spot.selfPercent)}, total ${pct(spot.totalPercent)}${spot.source ? ` (${spot.source})` : ''}`)
    return `${[`Help me speed up ${input.target}. These are the top CPU hot spots from a profiler trace:`, '', ...rows, '', 'Find these methods in the project, explain why they are slow, and suggest the changes with the biggest effect.'].join('\n')}\n`
  }
  const top = input.growth.slice(0, HANDOFF_ROWS)
  const rows = top.map((row, index) => `${index + 1}. ${clip(row.type, 200)}: ${formatBytesDelta(row.sizeDelta)}, ${signedNumber(row.countDelta)} objects`)
  const total = input.totalDelta !== undefined ? ` The heap changed by ${formatBytesDelta(input.totalDelta)} overall.` : ''
  return `${[`Help me find a memory leak in ${input.target}. Two heap snapshots were compared.${total} The types that grew most:`, '', ...rows, '', 'Find where these objects are created and kept alive in this project, and suggest a fix.'].join('\n')}\n`
}

const HTTP_ROW = /^\d{2}:\d{2}:\d{2}\.\d{3}\s+(?:INFO|WARN|ERROR)\s+([A-Z-]+)\s+(\/\S*)\s+([1-5]\d\d)\s*$/

/** A live ASP.NET request row ("12:00:01.123 ERROR GET /orders  500") as its parts, or null for any other line. */
export function parseHttpRow(message: string): { method: string; path: string; status: number } | null {
  const match = HTTP_ROW.exec(message)
  return match ? { method: match[1], path: match[2], status: Number(match[3]) } : null
}

const isProblem = (row: LogRow): boolean => row.level === 'error' || row.level === 'warn'

/** The errors and warnings when there are any, otherwise the rows as shown. */
export function rowsForAgent(rows: readonly LogRow[]): LogRow[] {
  const problems = rows.filter(isProblem)
  return problems.length > 0 ? problems : [...rows]
}

export const rowCanAsk = (row: LogRow): boolean => isProblem(row) || parseHttpRow(row.message) !== null

const PROFILE_TOP = 12

/** The prompt for what a profiler tab shows, or null when that tab has nothing loaded yet. */
export function profilerPromptFor(tab: 'hot' | 'flame' | 'heap' | 'counters', target: string, flame: FlameData | null, diff: HeapDiff | null): string | null {
  if (tab === 'heap') {
    if (!diff) return null
    const growth = diff.rows.filter((row) => row.bytesDelta > 0 || row.countDelta > 0).sort((a, b) => b.bytesDelta - a.bytesDelta).slice(0, PROFILE_TOP)
    return growth.length === 0 ? null : formatProfilerPrompt({ kind: 'heap', target, totalDelta: diff.bytesDelta, growth: growth.map((row) => ({ type: row.name, sizeDelta: row.bytesDelta, countDelta: row.countDelta })) })
  }
  if (tab === 'counters' || !flame || flame.hot.length === 0) return null
  const total = flame.totalMs || 1
  const hotspots = [...flame.hot].sort((a, b) => b.self - a.self).slice(0, PROFILE_TOP).map((spot) => ({ name: spot.name, selfPercent: (spot.self / total) * 100, totalPercent: (spot.total / total) * 100 }))
  return formatProfilerPrompt({ kind: 'cpu', target, hotspots })
}
