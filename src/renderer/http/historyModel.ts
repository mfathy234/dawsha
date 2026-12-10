import type { HistoryEntry, StoredResponse } from '../../shared/http/types'
import { extensionOf, formatBody, kindOfContentType } from './bodyFormat'

export type WhoFilter = 'any' | 'you' | 'agent' | 'runner'
export type StatusFilter = 'any' | '2xx' | '3xx' | '4xx' | '5xx' | 'failed'

export interface HistoryQuery {
  text: string
  status: StatusFilter
  method: string
  who: WhoFilter
}

export const EMPTY_QUERY: HistoryQuery = { text: '', status: 'any', method: 'any', who: 'any' }

export function whoOf(entry: HistoryEntry): Exclude<WhoFilter, 'any'> {
  if (entry.runId) return 'runner'
  return entry.caller.kind === 'agent' ? 'agent' : 'you'
}

export function whoLabel(entry: HistoryEntry): string {
  const who = whoOf(entry)
  if (who === 'runner') return 'Runner'
  if (entry.caller.kind === 'agent') return `${entry.caller.agent.charAt(0).toUpperCase()}${entry.caller.agent.slice(1)} in ${entry.caller.title || 'a session'}`
  return 'You'
}

const statusMatches = (status: number | null, filter: StatusFilter): boolean => {
  if (filter === 'any') return true
  if (filter === 'failed') return status === null || status >= 400
  return status !== null && status >= Number(filter[0]) * 100 && status < (Number(filter[0]) + 1) * 100
}

export function filterHistory(entries: readonly HistoryEntry[], query: HistoryQuery): HistoryEntry[] {
  const text = query.text.trim().toLowerCase()
  return entries.filter((entry) => {
    if (query.method !== 'any' && entry.method.toUpperCase() !== query.method) return false
    if (!statusMatches(entry.status, query.status)) return false
    if (query.who !== 'any' && whoOf(entry) !== query.who) return false
    return text === '' || `${entry.method} ${entry.url} ${entry.status ?? 'err'} ${whoLabel(entry)}`.toLowerCase().includes(text)
  })
}

export function methodsIn(entries: readonly HistoryEntry[]): string[] {
  return [...new Set(entries.map((entry) => entry.method.toUpperCase()))].sort()
}

/** The run before this one: the same saved request when there is one, else the same method and URL. Entries are newest first. */
export function previousRun(entries: readonly HistoryEntry[], entry: HistoryEntry): HistoryEntry | null {
  const same = (other: HistoryEntry): boolean => (entry.requestId !== null && entry.collectionId !== null ? other.requestId === entry.requestId && other.collectionId === entry.collectionId : other.method === entry.method && other.url === entry.url)
  return entries.filter((other) => other.id !== entry.id && other.at <= entry.at && same(other)).sort((a, b) => b.at - a.at)[0] ?? null
}

export interface DiffInput {
  base: string
  text: string
  path: string
}

export function compareInput(previous: StoredResponse, current: StoredResponse): DiffInput | null {
  if (previous.bodyText === null || current.bodyText === null) return null
  const kind = kindOfContentType(current.contentType, current.bodyText)
  const pretty = (stored: StoredResponse): string => formatBody(stored.bodyText ?? '', kind) ?? stored.bodyText ?? ''
  return { base: pretty(previous), text: pretty(current), path: `response.${extensionOf(kind)}` }
}
