import {
  addNotification,
  consumeAction,
  markAllRead,
  nextNotificationId,
  type NotificationAction,
  type NotificationEntry,
  type NotificationKind,
  type NotificationMeta,
  type NotificationSource,
  type StoredNotification
} from '../shared/notifications'

let entries: readonly NotificationEntry[] = []
let nextId = 1
const listeners = new Set<() => void>()

function commit(next: readonly NotificationEntry[]): void {
  if (next === entries) return
  entries = next
  for (const listener of [...listeners]) listener()
}

export const notificationEntries = (): readonly NotificationEntry[] => entries

export function subscribeNotifications(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export function recordNotification(message: string, kind: NotificationKind, action?: NotificationAction, group?: string, meta: NotificationMeta = {}): number {
  const id = nextId
  nextId += 1
  const source = meta.source ?? (kind === 'needs' ? 'needs' : 'app')
  commit(addNotification(entries, { id, message, kind, source, at: Date.now(), read: false, action, group, ...(meta.target ? { target: meta.target } : {}) }))
  return id
}

/** Loads the history saved by an earlier run; only before anything new has been recorded. */
export function restoreNotifications(stored: readonly StoredNotification[]): void {
  if (entries.length > 0 || stored.length === 0) return
  nextId = nextNotificationId(stored)
  commit(stored.map((entry) => ({ ...entry })))
}

export const markNotificationsRead = (): void => commit(markAllRead(entries))

export const consumeNotificationAction = (id: number): void => commit(consumeAction(entries, id))

export const clearNotificationHistory = (): void => commit([])

/** A notice about one session: clicking it jumps to that pane. */
export function recordPaneNotice(paneId: string, message: string, source: NotificationSource, group?: string): number {
  return recordNotification(message, 'info', undefined, group, { source, target: { type: 'pane', paneId } })
}
