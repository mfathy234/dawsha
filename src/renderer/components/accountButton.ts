import './accounts.css'
import { h, icon, leave, placeNearAnchor } from '../dom'
import { ICONS } from '../icons'
import type { AccountsReport, ClaudeAccount } from '../../shared/accounts'
import { accountsReport, findAccount, onAccounts, refreshAccountLimits } from '../accounts/accountsClient'
import { accountAvatar, accountSwitcher } from './accountSwitcher'
import type { AppState } from '../state'

/** What the button shows: the saved active account, or the live login before anything is saved. */
type Shown = Pick<ClaudeAccount, 'label' | 'email' | 'color'> & { plan: string | null; saved: boolean }

/** The short name on the button: the label, else the part of the email before the @. */
const shortName = (account: Pick<ClaudeAccount, 'label' | 'email'>): string => account.label.trim() || account.email.split('@')[0] || account.email

function shownAccount(report: AccountsReport | null): Shown | null {
  if (!report?.available) return null
  const active = findAccount(report.activeId)
  if (active) return { ...active, saved: true }
  if (report.live) return { label: '', email: report.live.email, color: 'slate', plan: report.live.plan, saved: false }
  if (report.pendingAdd) return { label: 'Signing in', email: '', color: 'slate', plan: null, saved: false }
  return report.accounts.length > 0 ? { label: 'Not signed in', email: '', color: 'slate', plan: null, saved: false } : null
}

/**
 * The account switcher on the main screen: the active Claude account's avatar and name, next to the bell and Settings
 * (or at the sidebar foot in the Sidebar frame). A click lists every saved account to switch to. It is there whenever
 * Claude is signed in, whether or not any limits have been reported, so switching never depends on the limits pill.
 */
export class AccountButton {
  readonly el = h('button', { class: 'account-button', type: 'button', id: 'account-button', hidden: true, 'aria-haspopup': 'dialog', 'aria-expanded': 'false' })
  private popover: HTMLElement | null = null
  private enabled = true
  private signature = ''
  private readonly outside = (event: Event): void => {
    const target = event.target as Node
    if (this.popover && !this.popover.contains(target) && !this.el.contains(target)) this.close()
  }

  constructor() {
    this.el.addEventListener('click', () => this.toggle())
    onAccounts(() => this.render())
  }

  /** Called with every app state: only the setting that shows or hides the button matters here. */
  update(state: AppState): void {
    if (state.settings.accounts.showInTopbar === this.enabled) return
    this.enabled = state.settings.accounts.showInTopbar
    this.render()
  }

  private render(): void {
    const report = accountsReport()
    const shown = this.enabled ? shownAccount(report) : null
    const signature = JSON.stringify([shown, report?.accounts.length ?? 0])
    if (signature !== this.signature) {
      this.signature = signature
      this.el.hidden = shown === null
      if (shown) {
        const name = shown.email ? shortName(shown) : shown.label
        const detail = shown.email
          ? `Claude account: ${shown.email}${shown.plan ? ` (${shown.plan})` : ''}${shown.saved ? '' : ' · not saved yet'}. Switch accounts`
          : `Claude: ${shown.label}. Switch accounts`
        this.el.setAttribute('aria-label', detail)
        this.el.title = detail
        this.el.classList.toggle('unsaved', !shown.saved)
        this.el.replaceChildren(
          shown.email ? accountAvatar(shown, 'sm') : h('span', { class: 'acct-avatar acct-sm', 'data-color': 'slate', 'aria-hidden': 'true' }, '?'),
          h('span', { class: 'account-button-name' }, name),
          h('span', { class: 'account-button-chevron', 'aria-hidden': 'true' }, icon(ICONS.chevronDown)))
      }
    }
    if (this.popover) this.fill(this.popover)
  }

  private toggle(): void {
    if (this.popover) {
      this.close(true)
      return
    }
    const popover = h('div', { class: 'popover account-popover floating', role: 'dialog', 'aria-label': 'Claude accounts', id: 'account-popover' })
    popover.addEventListener('keydown', (event) => {
      if (event.key !== 'Escape') return
      event.stopPropagation()
      this.close(true)
    })
    this.popover = popover
    this.fill(popover)
    refreshAccountLimits()
    document.body.appendChild(popover)
    placeNearAnchor(popover, this.el, 6)
    this.el.setAttribute('aria-expanded', 'true')
    ;(popover.querySelector<HTMLElement>('.acct-row:not(.active)') ?? popover.querySelector<HTMLElement>('button'))?.focus()
    setTimeout(() => {
      if (this.popover === popover) document.addEventListener('pointerdown', this.outside, true)
    }, 0)
  }

  private fill(popover: HTMLElement): void {
    const report = accountsReport()
    const focusedId = popover.contains(document.activeElement) ? (document.activeElement as HTMLElement).id || (document.activeElement as HTMLElement).getAttribute('data-account-id') : null
    const switcher = accountSwitcher(report, { now: Date.now(), close: () => this.close() })
    const intro = report && report.accounts.length === 0
      ? h('p', { class: 'account-popover-intro' }, 'Save this login, then add your other Claude accounts to switch between them in one click.')
      : null
    popover.replaceChildren(
      h('div', { class: 'popover-title account-popover-title' }, 'Claude accounts'),
      ...(intro ? [intro] : []),
      switcher ?? h('p', { class: 'account-popover-intro' }, report?.reason ?? 'Claude Code is not signed in.'))
    if (focusedId) (popover.querySelector<HTMLElement>(`#${CSS.escape(focusedId)}`) ?? popover.querySelector<HTMLElement>(`[data-account-id="${CSS.escape(focusedId)}"]`))?.focus()
  }

  private close(returnFocus = false): void {
    document.removeEventListener('pointerdown', this.outside, true)
    leave(this.popover)
    this.popover = null
    this.el.setAttribute('aria-expanded', 'false')
    if (returnFocus) this.el.focus()
  }
}
