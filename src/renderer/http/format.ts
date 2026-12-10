import type { HttpMethod } from '../../shared/http/types'

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10 * 1024 ? 1 : 0)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export function formatMs(ms: number | null): string {
  if (ms === null) return ''
  if (ms < 1000) return `${Math.round(ms)} ms`
  return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`
}

export const statusTone = (status: number | null): 'ok' | 'warn' | 'bad' | 'none' => (status === null ? 'none' : status < 300 ? 'ok' : status < 400 ? 'warn' : 'bad')

export const METHOD_LABELS: Record<string, string> = { GQL: 'GQL', WS: 'WS' }

export const methodClass = (method: string): string => `hx-m-${method.toUpperCase()}`

export const methodShort = (method: HttpMethod | string, kind?: string): string => (kind === 'graphql' ? 'GQL' : kind === 'websocket' ? 'WS' : method.length > 5 ? method.slice(0, 3) : method)

export function clockTime(at: number): string {
  const date = new Date(at)
  const two = (value: number): string => String(value).padStart(2, '0')
  return `${two(date.getHours())}:${two(date.getMinutes())}`
}

export function dayLabel(at: number, now = Date.now()): string {
  const day = (value: number): number => Math.floor(new Date(value).setHours(0, 0, 0, 0) / 86_400_000)
  const diff = day(now) - day(at)
  if (diff <= 0) return 'Today'
  if (diff === 1) return 'Yesterday'
  return new Date(at).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
}

export function pathOf(url: string): string {
  const stripped = url.replace(/^[a-z][a-z0-9+.-]*:\/\/[^/]*/i, '').replace(/^\{\{[^}]+\}\}/, '')
  return stripped === '' ? '/' : stripped
}

export function callerName(caller: { kind: 'user' } | { kind: 'agent'; agent: string; title: string }): string {
  if (caller.kind === 'user') return 'You'
  return caller.agent.charAt(0).toUpperCase() + caller.agent.slice(1)
}
