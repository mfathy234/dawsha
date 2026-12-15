export type NotificationKind = 'info' | 'error' | 'needs'

/** Where a notice came from, so the center can filter by it. */
export type NotificationSource = 'needs' | 'done' | 'limit' | 'pr' | 'http' | 'service' | 'app'

export const NOTIFICATION_SOURCES: readonly NotificationSource[] = ['needs', 'done', 'limit', 'pr', 'http', 'service', 'app']

export const SOURCE_LABELS: Readonly<Record<NotificationSource, string>> = {
  needs: 'Needs you',
  done: 'Done',
  limit: 'Limits',
  pr: 'Pull requests',
  http: 'HTTP',
  service: 'Services',
  app: 'App'
}

/** The part of the app a notice jumps to; plain data, so it survives a restart. */
export type NotificationTarget = { type: 'pane'; paneId: string } | { type: 'view'; view: 'http' | 'services' | 'files' | 'work' | 'home' | 'brief' }

export interface NotificationMeta {
  source?: NotificationSource
  target?: NotificationTarget
}

export interface NotificationAction {
  label: string
  run: () => void
  /** False once the action no longer makes sense, for example its session is gone. */
  valid?: () => boolean
}

export interface NotificationEntry {
  id: number
  message: string
  kind: NotificationKind
  at: number
  read: boolean
  source: NotificationSource
  target?: NotificationTarget
  /** The project the notice is about; notices without one are listed under General. */
  group?: string
  action?: NotificationAction
}

export const MAX_NOTIFICATIONS = 200

/** Newest first, capped. */
export function addNotification(list: readonly NotificationEntry[], entry: NotificationEntry): NotificationEntry[] {
  return [entry, ...list].slice(0, MAX_NOTIFICATIONS)
}

export const unreadCount = (list: readonly NotificationEntry[]): number => list.filter((entry) => !entry.read).length

/** Same array when everything is already read, so callers can skip a re-render. */
export function markAllRead(list: readonly NotificationEntry[]): readonly NotificationEntry[] {
  return unreadCount(list) === 0 ? list : list.map((entry) => (entry.read ? entry : { ...entry, read: true }))
}

/** An action runs once: Undo or Reopen twice would do the wrong thing. */
export function consumeAction(list: readonly NotificationEntry[], id: number): NotificationEntry[] {
  return list.map((entry) => {
    if (entry.id !== id || !entry.action) return entry
    const { action: _used, ...rest } = entry
    return rest
  })
}

export const actionAvailable = (entry: NotificationEntry): boolean => !!entry.action && (entry.action.valid?.() ?? true)

/** Ids that are needing the user now but were not at the last look. */
export function newlyNeeding(previous: ReadonlySet<string>, current: readonly string[]): string[] {
  return current.filter((id) => !previous.has(id))
}

export const needsMessage = (title: string, project: string | null): string =>
  project ? `${title} in ${project} needs you` : `${title} needs you`

export const badgeText = (count: number): string => (count > 9 ? '9+' : String(count))

export const bellLabel = (count: number): string => (count > 0 ? `Notifications, ${count} unread` : 'Notifications')

export const GENERAL_GROUP = 'General'

export interface NotificationGroup {
  name: string
  entries: readonly NotificationEntry[]
  unread: number
}

/** Entries grouped by project (or General), the group with the newest entry first and each group newest first. */
export function groupNotifications(list: readonly NotificationEntry[]): NotificationGroup[] {
  const byName = new Map<string, NotificationEntry[]>()
  for (const entry of [...list].sort((a, b) => b.at - a.at || b.id - a.id)) {
    const name = entry.group?.trim() || GENERAL_GROUP
    byName.set(name, [...(byName.get(name) ?? []), entry])
  }
  return [...byName].map(([name, entries]) => ({ name, entries, unread: unreadCount(entries) }))
}

/** What Clear all is about to remove, for the confirmation: "12 notifications (Smoke 5, General 7)". */
export function clearSummary(list: readonly NotificationEntry[]): string {
  const noun = `${list.length} notification${list.length === 1 ? '' : 's'}`
  const groups = groupNotifications(list)
  return groups.length < 2 ? noun : `${noun} (${groups.map((group) => `${group.name} ${group.entries.length}`).join(', ')})`
}

export type NotificationFilter = { source: NotificationSource | 'all'; unreadOnly: boolean }

export const ALL_NOTIFICATIONS: NotificationFilter = { source: 'all', unreadOnly: false }

/** `fresh` is the set of ids that still count as unread in the open list. */
export function filterNotifications(list: readonly NotificationEntry[], filter: NotificationFilter, fresh: ReadonlySet<number>): NotificationEntry[] {
  return list.filter((entry) => (filter.source === 'all' || entry.source === filter.source) && (!filter.unreadOnly || fresh.has(entry.id)))
}

/** Sources that have at least one entry, in the fixed order, for the filter menu. */
export const sourcesPresent = (list: readonly NotificationEntry[]): NotificationSource[] =>
  NOTIFICATION_SOURCES.filter((source) => list.some((entry) => entry.source === source))

/** What is written to settings: no functions, capped, newest first. */
export interface StoredNotification {
  id: number
  message: string
  kind: NotificationKind
  source: NotificationSource
  at: number
  read: boolean
  group?: string
  target?: NotificationTarget
}

const MAX_STORED_TEXT = 500
const VIEW_TARGETS = ['http', 'services', 'files', 'work', 'home', 'brief'] as const

export function toStored(list: readonly NotificationEntry[]): StoredNotification[] {
  return list.slice(0, MAX_NOTIFICATIONS).map(({ id, message, kind, source, at, read, group, target }) => ({
    id, message: message.slice(0, MAX_STORED_TEXT), kind, source, at, read, ...(group ? { group } : {}), ...(target ? { target } : {})
  }))
}

function sanitizeTarget(value: unknown): NotificationTarget | undefined {
  if (typeof value !== 'object' || value === null) return undefined
  const raw = value as Record<string, unknown>
  if (raw.type === 'pane' && typeof raw.paneId === 'string' && raw.paneId.length > 0 && raw.paneId.length <= 200) return { type: 'pane', paneId: raw.paneId }
  if (raw.type === 'view' && (VIEW_TARGETS as readonly unknown[]).includes(raw.view)) return { type: 'view', view: raw.view as (typeof VIEW_TARGETS)[number] }
  return undefined
}

export function sanitizeStoredNotifications(value: unknown): StoredNotification[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<number>()
  const out: StoredNotification[] = []
  for (const item of value) {
    if (typeof item !== 'object' || item === null) continue
    const raw = item as Record<string, unknown>
    if (typeof raw.id !== 'number' || !Number.isInteger(raw.id) || seen.has(raw.id)) continue
    if (typeof raw.message !== 'string' || raw.message.trim() === '' || typeof raw.at !== 'number' || !Number.isFinite(raw.at)) continue
    const kind: NotificationKind = raw.kind === 'error' || raw.kind === 'needs' ? raw.kind : 'info'
    const source = (NOTIFICATION_SOURCES as readonly unknown[]).includes(raw.source) ? (raw.source as NotificationSource) : 'app'
    const target = sanitizeTarget(raw.target)
    seen.add(raw.id)
    out.push({
      id: raw.id, message: raw.message.slice(0, MAX_STORED_TEXT), kind, source, at: raw.at, read: raw.read === true,
      ...(typeof raw.group === 'string' && raw.group.trim() !== '' ? { group: raw.group.slice(0, 120) } : {}),
      ...(target ? { target } : {})
    })
  }
  return out.sort((a, b) => b.at - a.at || b.id - a.id).slice(0, MAX_NOTIFICATIONS)
}

export const nextNotificationId = (list: readonly { id: number }[]): number => list.reduce((max, entry) => Math.max(max, entry.id), 0) + 1
