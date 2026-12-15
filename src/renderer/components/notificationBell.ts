import { syncRailViewsCount } from './railCount'
import { h, icon, leave } from '../dom'
import {
  clearNotificationHistory,
  consumeNotificationAction,
  markNotificationsRead,
  notificationEntries,
  subscribeNotifications
} from '../notificationHistory'
import {
  ALL_NOTIFICATIONS,
  SOURCE_LABELS,
  actionAvailable,
  badgeText,
  bellLabel,
  clearSummary,
  filterNotifications,
  groupNotifications,
  sourcesPresent,
  unreadCount,
  type NotificationAction,
  type NotificationFilter,
  type NotificationGroup,
  type NotificationEntry,
  type NotificationKind,
  type NotificationSource
} from '../../shared/notifications'
import { actionForTarget } from '../notificationTargets'
import { selectMenu } from './selectMenu'
import { formatAgo } from '../../shared/updates'
import { ICONS } from '../icons'
import { confirmDialog } from './dialogs'
import { popupDismissButton } from './popupDismiss'
import { stateIcon } from './stateIcon'
import './notifications.css'

const POPOVER_WIDTH = 380
const TIME_REFRESH_MS = 30_000
export const BELL_SVG =
  '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></svg>'
const ALERT_SVG =
  '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4 M12 17h.01"/></svg>'
const KIND_LABELS: Record<NotificationKind, string> = { info: 'Info', error: 'Error', needs: 'Needs you' }

let active: NotificationBell | null = null

/** Opens or closes the notification popover from outside the top bar, such as the command palette. */
export function toggleNotifications(): void {
  active?.toggle()
}

function kindIcon(kind: NotificationKind): HTMLElement {
  if (kind === 'needs') return stateIcon('needs')
  return icon(kind === 'error' ? ALERT_SVG : ICONS.info)
}

export class NotificationBell {
  readonly el: HTMLButtonElement
  private readonly badge = h('span', { class: 'bell-badge', 'aria-hidden': 'true', hidden: true })
  private popover: HTMLElement | null = null
  private confirming = false
  private fresh = new Set<number>()
  private filter: NotificationFilter = ALL_NOTIFICATIONS
  private frame = 0
  private timer: ReturnType<typeof setInterval> | undefined

  constructor() {
    this.el = h(
      'button',
      { class: 'btn ghost topbar-tool bell-button', type: 'button', id: 'notifications-button', 'aria-haspopup': 'dialog', 'aria-expanded': 'false', title: 'Notifications', onClick: () => this.toggle() },
      h('span', { class: 'tool-icon', 'aria-hidden': 'true' }, icon(BELL_SVG)),
      this.badge
    )
    active = this
    subscribeNotifications(() => this.schedule())
    this.sync()
  }

  toggle(): void {
    if (this.popover) this.close(true)
    else this.open()
  }

  /** Many notices in a row cost one update per frame. */
  private schedule(): void {
    if (this.frame) return
    this.frame = requestAnimationFrame(() => {
      this.frame = 0
      this.sync()
    })
  }

  private sync(): void {
    if (this.popover) markNotificationsRead()
    const count = unreadCount(notificationEntries())
    this.badge.hidden = count === 0
    this.badge.textContent = badgeText(count)
    syncRailViewsCount(count)
    this.el.setAttribute('aria-label', bellLabel(count))
    if (this.popover) this.render()
  }

  private open(): void {
    this.fresh = new Set(notificationEntries().filter((entry) => !entry.read).map((entry) => entry.id))
    this.filter = ALL_NOTIFICATIONS
    this.popover = h('div', {
      class: 'popover notifications-popover',
      role: 'dialog',
      'aria-labelledby': 'notifications-title',
      tabindex: '-1',
      style: this.placement()
    })
    document.body.appendChild(this.popover)
    this.el.setAttribute('aria-expanded', 'true')
    document.addEventListener('pointerdown', this.outside, true)
    document.addEventListener('keydown', this.onKey, true)
    this.timer = setInterval(() => this.render(), TIME_REFRESH_MS)
    markNotificationsRead()
    this.render()
    this.popover.focus()
  }

  /** Under the bell; when the rail hides the bell, beside the rail's Views button it was moved into. */
  private placement(): string {
    const rect = this.el.getBoundingClientRect()
    const views = rect.width === 0 ? document.getElementById('rail-views') : null
    if (views) {
      const anchor = views.getBoundingClientRect()
      return `left:${Math.round(anchor.right + 8)}px;bottom:${Math.max(8, Math.round(window.innerHeight - anchor.bottom))}px;width:${POPOVER_WIDTH}px`
    }
    const right = Math.max(8, Math.round(window.innerWidth - rect.right))
    return `right:${right}px;top:${Math.round(rect.bottom + 6)}px;width:${POPOVER_WIDTH}px`
  }

  private close(returnFocus: boolean): void {
    if (!this.popover) return
    document.removeEventListener('pointerdown', this.outside, true)
    document.removeEventListener('keydown', this.onKey, true)
    clearInterval(this.timer)
    leave(this.popover)
    this.popover = null
    this.el.setAttribute('aria-expanded', 'false')
    if (returnFocus) this.el.focus()
  }

  private readonly outside = (event: Event): void => {
    const target = event.target as Node
    if (this.popover && !this.confirming && !this.popover.contains(target) && !this.el.contains(target)) this.close(false)
  }

  private readonly onKey = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape' || this.confirming) return
    event.preventDefault()
    event.stopPropagation()
    this.close(true)
  }

  private render(): void {
    const root = this.popover
    if (!root) return
    const hadFocus = root.contains(document.activeElement)
    const entries = notificationEntries()
    root.replaceChildren(
      h(
        'div',
        { class: 'popup-head notifications-head' },
        h('h2', { class: 'popover-title', id: 'notifications-title' }, 'Notifications'),
        this.fresh.size > 0 ? h('button', { class: 'btn ghost small', type: 'button', id: 'notifications-mark-read', onClick: () => this.markRead() }, 'Mark all read') : null,
        entries.length > 0 ? h('button', { class: 'btn ghost small', type: 'button', id: 'notifications-clear', onClick: () => void this.confirmClear() }, 'Clear all') : null,
        popupDismissButton(() => this.close(true))
      ),
      ...(entries.length > 0 ? [this.filters(entries)] : []),
      entries.length > 0 ? this.list(filterNotifications(entries, this.filter, this.fresh)) : this.empty()
    )
    if (hadFocus && !root.contains(document.activeElement)) root.focus()
  }

  private filters(entries: readonly NotificationEntry[]): HTMLElement {
    const unread = this.fresh.size
    const tab = (label: string, unreadOnly: boolean, id: string): HTMLElement =>
      h('button', { class: 'tab', type: 'button', id, 'aria-pressed': String(this.filter.unreadOnly === unreadOnly), onClick: () => this.setFilter({ ...this.filter, unreadOnly }) }, label)
    const present = sourcesPresent(entries)
    const select = h('select', { id: 'notifications-source', 'aria-label': 'Source', onChange: () => this.setFilter({ ...this.filter, source: select.value as NotificationSource | 'all' }) },
      h('option', { value: 'all' }, 'All sources'),
      ...present.map((source) => h('option', { value: source }, SOURCE_LABELS[source])))
    select.value = present.includes(this.filter.source as NotificationSource) ? this.filter.source : 'all'
    return h('div', { class: 'notifications-filters' },
      h('div', { class: 'segmented', role: 'group', 'aria-label': 'Show' }, tab('All', false, 'notifications-all'), tab(unread > 0 ? `Unread ${unread}` : 'Unread', true, 'notifications-unread')),
      present.length > 1 ? selectMenu(select) : null)
  }

  private setFilter(filter: NotificationFilter): void {
    this.filter = filter
    this.render()
  }

  /** Opening the list already counts everything as read; this also drops the dots. */
  private markRead(): void {
    this.fresh = new Set()
    this.render()
  }

  private async confirmClear(): Promise<void> {
    const count = notificationEntries().length
    if (count === 0 || this.confirming) return
    const noun = `${count} notification${count === 1 ? '' : 's'}`
    this.confirming = true
    const summary = clearSummary(notificationEntries())
    const groups = summary.includes('(') ? `
${summary.slice(summary.indexOf('('))}` : ''
    const confirmed = await confirmDialog({ title: 'Clear notifications?', body: `This removes ${noun} from the list.${groups}`, confirmLabel: `Clear ${noun}` })
    this.confirming = false
    if (!confirmed) {
      this.popover?.querySelector<HTMLElement>('#notifications-clear')?.focus()
      return
    }
    clearNotificationHistory()
  }

  private empty(): HTMLElement {
    return h(
      'div',
      { class: 'notifications-empty' },
      h('p', { class: 'notifications-empty-title' }, 'No notifications yet.'),
      h('p', { class: 'notifications-empty-note' }, 'Messages that pop up, and sessions that need you, are kept here.')
    )
  }

  private list(entries: readonly NotificationEntry[]): HTMLElement {
    const now = Date.now()
    if (entries.length === 0) return h('div', { class: 'notifications-empty' }, h('p', { class: 'notifications-empty-title' }, 'Nothing matches.'), h('p', { class: 'notifications-empty-note' }, 'Try All, or another source.'))
    const groups = groupNotifications(entries)
    return h('div', { class: 'notifications-groups' }, ...groups.map((group) => this.group(group, now)))
  }

  private group(group: NotificationGroup, now: number): HTMLElement {
    const fresh = group.entries.filter((entry) => this.fresh.has(entry.id)).length
    return h(
      'section',
      { class: 'notification-group' },
      h('h3', { class: 'notification-group-title' }, group.name, h('span', { class: 'notification-group-count' }, fresh > 0 ? `${fresh} new` : String(group.entries.length))),
      h('ul', { class: 'notifications-list', 'aria-label': `${group.name} notifications` }, ...group.entries.map((entry) => this.row(entry, now)))
    )
  }

  private targetAction(entry: NotificationEntry): NotificationAction | undefined {
    const action = actionForTarget(entry.target!)
    return action.valid?.() === false ? undefined : action
  }

  private row(entry: NotificationEntry, now: number): HTMLElement {
    const own = actionAvailable(entry) ? entry.action : undefined
    const jump: NotificationAction | undefined = own ?? (entry.target ? this.targetAction(entry) : undefined)
    const action = jump
    const run = (): void => {
      if (!action) return
      this.close(false)
      action.run()
      if (own) consumeNotificationAction(entry.id)
    }
    const fresh = this.fresh.has(entry.id)
    const item = h(
      'li',
      { class: `notification-item kind-${entry.kind}${fresh ? ' fresh' : ''}${action ? ' jumpable' : ''}`, 'data-kind': entry.kind },
      h('span', { class: 'notification-icon' }, kindIcon(entry.kind), fresh ? h('span', { class: 'notification-dot', title: 'Unread' }, h('span', { class: 'sr-only' }, 'Unread')) : null),
      h(
        'div',
        { class: 'notification-body' },
        h('span', { class: 'sr-only' }, `${KIND_LABELS[entry.kind]}: `),
        h('span', { class: 'notification-text', dir: 'auto' }, entry.message),
        h('time', { class: 'notification-time', datetime: new Date(entry.at).toISOString() }, `${SOURCE_LABELS[entry.source]} · ${formatAgo(entry.at, now)}`)
      ),
      action ? h('button', { class: 'btn small notification-action', type: 'button', onClick: run }, action.label) : null
    )
    // The whole row jumps to the session; the button stays as the keyboard path.
    if (action) item.addEventListener('click', (event) => { if (!(event.target as HTMLElement).closest('button')) run() })
    return item
  }
}
