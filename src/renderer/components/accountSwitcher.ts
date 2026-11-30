import './accounts.css'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { accountInitials, accountName, type AccountsReport, type ClaudeAccount } from '../../shared/accounts'
import type { AgentLimitEntry } from '../../shared/agentLimits'
import { dataAge } from '../../shared/agentLimits'
import { addAccount, saveCurrentAccount, switchAccount } from '../accounts/accountsClient'
import { openSettings } from '../actions'

/** The round initials badge an account wears everywhere: popover, settings, the limits pill. */
export function accountAvatar(account: Pick<ClaudeAccount, 'label' | 'email' | 'color'>, size: 'sm' | 'md' | 'lg' = 'md'): HTMLElement {
  return h('span', { class: `acct-avatar acct-${size}`, 'data-color': account.color, 'aria-hidden': 'true' }, accountInitials(account))
}

const WINDOW_NAMES: Record<string, string> = { five_hour: '5-hour', seven_day: 'Weekly' }
const SHORT_NAMES: Record<string, string> = { five_hour: '5h', seven_day: 'Wk' }

/** Used percent of a window, or null when there is no reading (or it has reset since). */
export function windowUse(limits: AgentLimitEntry | null, key: string, now: number): number | null {
  const window = limits?.windows.find((item) => item.key === key)
  if (!window) return null
  if (window.resetsAt !== null && window.resetsAt <= now) return 0
  return Math.max(0, Math.min(100, window.percent))
}

const level = (percent: number): string => (percent >= 95 ? 'full' : percent >= 80 ? 'high' : 'ok')

/** A thin meter: fill plus the number, so the reading never depends on colour alone. */
export function usageMeter(limits: AgentLimitEntry | null, key: string, now: number, compact = false): HTMLElement {
  const used = windowUse(limits, key, now)
  const name = WINDOW_NAMES[key] ?? key
  const label = compact ? SHORT_NAMES[key] ?? name : name
  if (used === null) {
    return h('span', { class: `acct-meter empty${compact ? ' compact' : ''}`, title: `${name}: no reading yet` },
      h('span', { class: 'acct-meter-name' }, label),
      h('span', { class: 'acct-meter-track' }),
      h('span', { class: 'acct-meter-value' }, '—'))
  }
  const fill = h('span', { class: 'acct-meter-fill' })
  fill.style.width = `${used}%`
  return h('span', { class: `acct-meter lvl-${level(used)}${compact ? ' compact' : ''}`, title: `${name}: ${Math.round(used)}% used`, role: 'img', 'aria-label': `${name} limit ${Math.round(used)}% used` },
    h('span', { class: 'acct-meter-name' }, label),
    h('span', { class: 'acct-meter-track' }, fill),
    h('span', { class: 'acct-meter-value' }, `${Math.round(used)}%`))
}

export const readingAge = (limits: AgentLimitEntry | null, now: number): string => (limits ? `as of ${dataAge(limits.at, now)}` : 'no reading yet')

/** Up/Down move between rows, Home/End jump, like a menu. */
function rovingKeys(list: HTMLElement): void {
  list.addEventListener('keydown', (event) => {
    const rows = [...list.querySelectorAll<HTMLButtonElement>('.acct-row:not([disabled])')]
    const index = rows.indexOf(document.activeElement as HTMLButtonElement)
    if (index < 0) return
    const next = event.key === 'ArrowDown' ? index + 1 : event.key === 'ArrowUp' ? index - 1 : event.key === 'Home' ? 0 : event.key === 'End' ? rows.length - 1 : null
    if (next === null) return
    event.preventDefault()
    rows[(next + rows.length) % rows.length]?.focus()
  })
}

export interface SwitcherOptions {
  now: number
  /** Closes the surrounding popover before an action opens a dialog or moves the view. */
  close: () => void
}

/**
 * The Claude block of the limits popover: every saved account with its last 5-hour reading; a click switches. With
 * nothing saved yet it offers to save the current login instead, so the feature is found where the email already shows.
 */
export function accountSwitcher(report: AccountsReport | null, options: SwitcherOptions): HTMLElement | null {
  if (!report) return null
  if (!report.available) return null
  const { now, close } = options
  const liveSaved = report.activeId !== null
  if (report.accounts.length === 0) {
    if (!report.live) return null
    return h('div', { class: 'acct-switcher empty' },
      h('button', { class: 'btn ghost small acct-inline-action', type: 'button', id: 'acct-save-current', onClick: () => { close(); void saveCurrentAccount() } }, icon(ICONS.plus), 'Save this login to switch accounts'))
  }
  const rows = report.accounts.map((account) => {
    const active = account.id === report.activeId
    const sub = [account.label.trim() ? account.email : null, account.plan, account.enabled ? null : 'paused'].filter(Boolean).join(' \u00b7 ')
    return h('button', {
      class: `acct-row${active ? ' active' : ''}`,
      type: 'button',
      role: 'menuitemradio',
      'aria-checked': String(active),
      'data-account-id': account.id,
      title: active ? `${account.email} is active` : `Switch to ${account.email}`,
      onClick: () => {
        close()
        if (!active) void switchAccount(account.id)
      }
    },
    accountAvatar(account, 'sm'),
    h('span', { class: 'acct-text' },
      h('span', { class: 'acct-name' }, accountName(account)),
      account.needsLogin
        ? h('span', { class: 'acct-sub acct-warn' }, 'Sign in again')
        : sub ? h('span', { class: 'acct-sub' }, sub) : null),
    h('span', { class: 'acct-meters', title: account.limits ? readingAge(account.limits, now) : 'No reading yet' },
      usageMeter(account.limits, 'five_hour', now, true),
      usageMeter(account.limits, 'seven_day', now, true)),
    active ? h('span', { class: 'acct-check' }, icon(ICONS.check), h('span', { class: 'sr-only' }, 'Active')) : h('span', { class: 'acct-check placeholder' }))
  })
  const list = h('div', { class: 'acct-list', role: 'menu', 'aria-label': 'Claude accounts' }, ...rows)
  rovingKeys(list)
  const pending = report.pendingAdd
  return h('div', { class: 'acct-switcher' },
    list,
    pending ? h('p', { class: 'acct-pending', role: 'status' }, h('span', { class: 'acct-spinner', 'aria-hidden': 'true' }), 'Waiting for you to sign in in the Claude tab…') : null,
    h('div', { class: 'acct-switcher-foot' },
      !liveSaved && report.live && !pending
        ? h('button', { class: 'btn ghost small acct-inline-action', type: 'button', id: 'acct-save-current', onClick: () => { close(); void saveCurrentAccount() } }, icon(ICONS.plus), `Save ${report.live.email}`)
        : h('button', { class: 'btn ghost small acct-inline-action', type: 'button', id: 'acct-add', disabled: pending !== null, onClick: () => { close(); void addAccount() } }, icon(ICONS.plus), 'Add account'),
      h('button', { class: 'btn ghost small acct-inline-action', type: 'button', id: 'acct-manage', onClick: () => { close(); openSettings('accounts') } }, 'Manage…'))
  )
}
