import { diffLines, splitLines } from '../lineDiff'
import type { EnvVariable, Environment, HttpResponse, KeyValue } from './types'

export const MAX_DIFF_BODY_LINES = 4000
export const SECRET_PREVIEW = '••••••••'

export type BodyDiffLine = { type: 'same' | 'del' | 'add'; line: string }

export interface HeaderChange {
  name: string
  kind: 'added' | 'removed' | 'changed'
  before: string | null
  after: string | null
}

export interface BodyDiff {
  available: boolean
  note: string | null
  lines: BodyDiffLine[]
  added: number
  removed: number
  truncated: boolean
}

export interface ResponseDiff {
  status: { before: number; after: number; changed: boolean; label: string }
  timing: { beforeMs: number; afterMs: number; deltaMs: number; label: string }
  size: { before: number; after: number; delta: number; label: string }
  headers: HeaderChange[]
  body: BodyDiff
  changed: boolean
}

const signed = (value: number, unit: string): string => `${value > 0 ? '+' : value < 0 ? '-' : '±'}${Math.abs(value)} ${unit}`

function headerMap(headers: readonly KeyValue[]): Map<string, string> {
  const map = new Map<string, string>()
  for (const header of headers) {
    const name = header.key.toLowerCase()
    map.set(name, map.has(name) ? `${map.get(name)}, ${header.value}` : header.value)
  }
  return map
}

export function diffHeaders(before: readonly KeyValue[], after: readonly KeyValue[]): HeaderChange[] {
  const a = headerMap(before)
  const b = headerMap(after)
  const names = [...new Set([...a.keys(), ...b.keys()])].sort()
  const changes: HeaderChange[] = []
  for (const name of names) {
    const x = a.get(name)
    const y = b.get(name)
    if (x === undefined && y !== undefined) changes.push({ name, kind: 'added', before: null, after: y })
    else if (x !== undefined && y === undefined) changes.push({ name, kind: 'removed', before: x, after: null })
    else if (x !== y) changes.push({ name, kind: 'changed', before: x ?? null, after: y ?? null })
  }
  return changes
}

function prettyBody(text: string, contentType: string): string {
  if (!/json/i.test(contentType) && !/^\s*[[{]/.test(text)) return text
  try {
    return JSON.stringify(JSON.parse(text), null, 2)
  } catch {
    return text
  }
}

export function diffBodies(before: HttpResponse, after: HttpResponse): BodyDiff {
  if (before.bodyText === null || after.bodyText === null) {
    return { available: false, note: 'A body was saved to a file because it is over the body cap, so it is not compared.', lines: [], added: 0, removed: 0, truncated: false }
  }
  const a = splitLines(prettyBody(before.bodyText, before.contentType))
  const b = splitLines(prettyBody(after.bodyText, after.contentType))
  const truncated = a.length > MAX_DIFF_BODY_LINES || b.length > MAX_DIFF_BODY_LINES
  const ops = diffLines(a.slice(0, MAX_DIFF_BODY_LINES), b.slice(0, MAX_DIFF_BODY_LINES))
  return {
    available: true,
    note: truncated ? `Only the first ${MAX_DIFF_BODY_LINES} lines of each body are compared.` : null,
    lines: ops,
    added: ops.filter((op) => op.type === 'add').length,
    removed: ops.filter((op) => op.type === 'del').length,
    truncated
  }
}

export function diffHttpResponses(baseline: HttpResponse, current: HttpResponse): ResponseDiff {
  const deltaMs = Math.round(current.timing.totalMs - baseline.timing.totalMs)
  const deltaBytes = current.bodyBytes - baseline.bodyBytes
  const headers = diffHeaders(baseline.headers, current.headers)
  const body = diffBodies(baseline, current)
  const statusChanged = baseline.status !== current.status
  return {
    status: { before: baseline.status, after: current.status, changed: statusChanged, label: statusChanged ? `${baseline.status} → ${current.status}` : String(current.status) },
    timing: { beforeMs: baseline.timing.totalMs, afterMs: current.timing.totalMs, deltaMs, label: signed(deltaMs, 'ms') },
    size: { before: baseline.bodyBytes, after: current.bodyBytes, delta: deltaBytes, label: signed(deltaBytes, 'B') },
    headers,
    body,
    changed: statusChanged || body.added > 0 || body.removed > 0 || headers.length > 0
  }
}

/** True when the status or the body differs: what the Diff tab badge shows. */
export const responseDiffers = (baseline: HttpResponse, current: HttpResponse): boolean => {
  if (baseline.status !== current.status) return true
  if (baseline.bodyText === null || current.bodyText === null) return baseline.bodyBytes !== current.bodyBytes
  return prettyBody(baseline.bodyText, baseline.contentType) !== prettyBody(current.bodyText, current.contentType)
}

/* ---------- Environment matrix ---------- */

export type CellStatus = 'present' | 'empty' | 'missing' | 'disabled' | 'secret'

export interface MatrixCell {
  columnId: string
  status: CellStatus
  /** The value for a present cell; a fixed mask for a secret; '' otherwise. Never a secret's plaintext. */
  preview: string
}

export interface MatrixRow {
  key: string
  cells: MatrixCell[]
  /** Present values that are not all the same. */
  differs: boolean
  /** Some environment lacks a usable value (missing, empty or disabled) that globals do not cover. */
  incomplete: boolean
}

export interface EnvMatrix {
  columns: Array<{ id: string; name: string }>
  rows: MatrixRow[]
}

const effectiveValue = (variable: EnvVariable): string => (variable.currentValue !== '' ? variable.currentValue : variable.sharedValue)

function cellFor(columnId: string, variables: readonly EnvVariable[], key: string): MatrixCell {
  const variable = variables.find((entry) => entry.key === key)
  if (!variable) return { columnId, status: 'missing', preview: '' }
  if (!variable.enabled) return { columnId, status: 'disabled', preview: variable.type === 'secret' ? '' : effectiveValue(variable) }
  if (variable.type === 'secret') return { columnId, status: 'secret', preview: SECRET_PREVIEW }
  const value = effectiveValue(variable)
  return value === '' ? { columnId, status: 'empty', preview: '' } : { columnId, status: 'present', preview: value }
}

export function buildEnvMatrix(globals: readonly EnvVariable[], environments: readonly Environment[]): EnvMatrix {
  const columns = [{ id: 'globals', name: 'Globals' }, ...environments.map((env) => ({ id: env.id, name: env.name }))]
  const sources: Array<readonly EnvVariable[]> = [globals, ...environments.map((env) => env.variables)]
  const keys = [...new Set(sources.flatMap((vars) => vars.map((entry) => entry.key).filter((key) => key !== '')))].sort((x, y) => x.localeCompare(y))
  const rows = keys.map((key): MatrixRow => {
    const cells = columns.map((column, index) => cellFor(column.id, sources[index], key))
    const values = new Set(cells.filter((cell) => cell.status === 'present').map((cell) => cell.preview))
    const covered = cells[0].status === 'present' || cells[0].status === 'secret'
    const lacking = (cell: MatrixCell): boolean => cell.status === 'missing' || cell.status === 'empty' || cell.status === 'disabled'
    const incomplete = covered ? false : environments.length === 0 ? lacking(cells[0]) : cells.slice(1).some(lacking)
    return { key, cells, differs: values.size > 1, incomplete }
  })
  return { columns, rows }
}

export function filterMatrix(matrix: EnvMatrix, query: string, onlyIssues: boolean): MatrixRow[] {
  const needle = query.trim().toLowerCase()
  return matrix.rows.filter((row) => (needle === '' || row.key.toLowerCase().includes(needle)) && (!onlyIssues || row.differs || row.incomplete))
}
