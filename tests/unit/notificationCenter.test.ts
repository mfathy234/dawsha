import { describe, expect, it } from 'vitest'
import {
  ALL_NOTIFICATIONS,
  MAX_NOTIFICATIONS,
  addNotification,
  filterNotifications,
  nextNotificationId,
  sanitizeStoredNotifications,
  sourcesPresent,
  toStored,
  type NotificationEntry
} from '../../src/shared/notifications'

const entry = (id: number, extra: Partial<NotificationEntry> = {}): NotificationEntry => ({ id, message: `m${id}`, kind: 'info', source: 'app', at: id, read: false, ...extra })

describe('notification center aggregation', () => {
  const list = [
    entry(5, { source: 'pr' }),
    entry(4, { source: 'needs', kind: 'needs' }),
    entry(3, { source: 'http' }),
    entry(2, { source: 'pr' }),
    entry(1, { source: 'limit' })
  ]

  it('lists the sources that have entries in a fixed order', () => {
    expect(sourcesPresent(list)).toEqual(['needs', 'limit', 'pr', 'http'])
  })

  it('filters by source and by unread', () => {
    const fresh = new Set([5, 3])
    expect(filterNotifications(list, ALL_NOTIFICATIONS, fresh)).toHaveLength(5)
    expect(filterNotifications(list, { source: 'pr', unreadOnly: false }, fresh).map((e) => e.id)).toEqual([5, 2])
    expect(filterNotifications(list, { source: 'all', unreadOnly: true }, fresh).map((e) => e.id)).toEqual([5, 3])
    expect(filterNotifications(list, { source: 'pr', unreadOnly: true }, fresh).map((e) => e.id)).toEqual([5])
  })

  it('caps the history at 200 entries and keeps the newest', () => {
    expect(MAX_NOTIFICATIONS).toBe(200)
    let many: NotificationEntry[] = []
    for (let id = 1; id <= MAX_NOTIFICATIONS + 10; id += 1) many = addNotification(many, entry(id))
    expect(many).toHaveLength(MAX_NOTIFICATIONS)
    expect(many[0].id).toBe(MAX_NOTIFICATIONS + 10)
  })
})

describe('notification persistence', () => {
  it('drops actions and keeps what a restart needs', () => {
    const stored = toStored([entry(2, { source: 'pr', group: 'Smoke', target: { type: 'pane', paneId: 'p1' }, action: { label: 'Show', run: () => undefined } })])
    expect(stored).toEqual([{ id: 2, message: 'm2', kind: 'info', source: 'pr', at: 2, read: false, group: 'Smoke', target: { type: 'pane', paneId: 'p1' } }])
    expect(JSON.stringify(stored)).not.toContain('action')
  })

  it('cuts long messages to 500 characters', () => {
    expect(toStored([entry(1, { message: 'x'.repeat(900) })])[0].message).toHaveLength(500)
  })

  it('rejects broken records, unknown sources and bad targets when loading', () => {
    const loaded = sanitizeStoredNotifications([
      { id: 1, message: 'ok', kind: 'error', source: 'bogus', at: 10, read: true, target: { type: 'view', view: 'hacker' } },
      { id: 1, message: 'duplicate id', at: 11 },
      { id: 'x', message: 'bad id', at: 1 },
      { id: 3, message: '   ', at: 1 },
      { id: 4, message: 'target', at: 12, source: 'service', target: { type: 'view', view: 'services' } },
      null,
      'text'
    ])
    expect(loaded.map((e) => e.id)).toEqual([4, 1])
    expect(loaded[1]).toMatchObject({ source: 'app', kind: 'error', read: true })
    expect(loaded[1].target).toBeUndefined()
    expect(loaded[0].target).toEqual({ type: 'view', view: 'services' })
  })

  it('treats anything that is not a list as empty and continues ids after the saved ones', () => {
    expect(sanitizeStoredNotifications({})).toEqual([])
    expect(sanitizeStoredNotifications(undefined)).toEqual([])
    expect(nextNotificationId([{ id: 4 }, { id: 9 }])).toBe(10)
    expect(nextNotificationId([])).toBe(1)
  })
})
