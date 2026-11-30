import './accounts.css'
import { h, icon, iconButton } from '../dom'
import { ICONS } from '../icons'
import { api } from '../api'
import { ACCOUNT_COLORS, accountName, type AccountColor, type AccountSettings, type AccountsReport, type ClaudeAccount } from '../../shared/accounts'
import { accountAvatar, readingAge, usageMeter } from './accountSwitcher'
import { openContextMenu } from './contextMenu'
import { toast } from './toast'
import {
  accountsReport,
  addAccount,
  cancelAdd,
  loadAccounts,
  onAccounts,
  refreshAccountLimits,
  removeAccount,
  saveCurrentAccount,
  setAccountSettings,
  switchAccount
} from '../accounts/accountsClient'

const COLOR_NAMES: Record<AccountColor, string> = { blue: 'Blue', violet: 'Violet', green: 'Green', amber: 'Amber', rose: 'Rose', teal: 'Teal', slate: 'Slate' }

function row(title: string, control: HTMLElement | null, ...notes: (HTMLElement | null)[]): HTMLElement {
  return h('div', { class: 'set-row' },
    h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, title), ...notes),
    control ? h('div', { class: 'set-control' }, control) : null)
}

const hint = (text: string): HTMLElement => h('p', { class: 'hint' }, text)

function choice<T extends string | number>(id: string, label: string, options: readonly (readonly [T, string])[], selected: T, pick: (value: T) => void, disabled = false): HTMLElement {
  return h('div', { class: 'segmented', id, role: 'group', 'aria-label': label },
    ...options.map(([value, text]) => h('button', { class: 'tab', type: 'button', 'data-value': String(value), 'aria-pressed': String(value === selected), disabled, onClick: () => pick(value) }, text)))
}

function toggle(id: string, label: string, checked: boolean, onChange: (value: boolean) => void): HTMLElement {
  return h('button', {
    class: 'toggle', type: 'button', id, role: 'switch', 'aria-label': label, 'aria-checked': String(checked),
    onClick: (event: Event) => {
      const button = event.currentTarget as HTMLButtonElement
      const next = button.getAttribute('aria-checked') !== 'true'
      button.setAttribute('aria-checked', String(next))
      onChange(next)
    }
  })
}

/**
 * Settings > Accounts: the saved Claude logins as cards (switch, rename, colour, order, pause, renew, remove) and the
 * preferences for what Dawsha does near a limit and with open tabs on a switch.
 */
export class AccountsSettingsPanel {
  readonly el = h('div', { class: 'acct-panel', id: 'accounts-panel' })
  private started = false
  private renaming: string | null = null
  private dragId: string | null = null
  private settings: AccountSettings | null = null
  private signature = ''

  activate(settings: AccountSettings): void {
    const firstShow = this.settings === null || this.el.getClientRects().length === 0
    this.settings = settings
    if (firstShow) refreshAccountLimits()
    if (!this.started) {
      this.started = true
      onAccounts(() => this.render(true))
      void loadAccounts()
    }
    this.render(false)
  }

  private render(force: boolean): void {
    const report = accountsReport()
    const signature = JSON.stringify([report, this.settings, this.renaming, Math.floor(Date.now() / 60_000)])
    if (!force && signature === this.signature) return
    this.signature = signature
    // Keep the rename field's focus and caret across a re-render.
    const focusedId = (document.activeElement as HTMLElement | null)?.id
    this.el.replaceChildren(...this.content(report))
    if (focusedId) document.getElementById(focusedId)?.focus()
  }

  private content(report: AccountsReport | null): HTMLElement[] {
    if (!report) return [h('p', { class: 'hint', role: 'status' }, 'Reading your saved accounts…')]
    if (!report.available) {
      return [h('div', { class: 'acct-notice warn', role: 'note' }, icon(ICONS.info), h('span', {}, report.reason ?? 'Switching accounts is not available here.'), null)]
    }
    const now = Date.now()
    const parts: HTMLElement[] = []
    const pending = report.pendingAdd
    if (pending) {
      parts.push(h('div', { class: 'acct-notice', role: 'status', id: 'accounts-pending' },
        h('span', { class: 'acct-spinner', 'aria-hidden': 'true' }),
        h('span', {}, h('strong', {}, 'Waiting for you to sign in. '), 'Finish the login in the Claude tab Dawsha opened; it is saved as soon as it completes. If Claude does not ask, type /login there.'),
        h('button', { class: 'btn ghost small', type: 'button', id: 'accounts-cancel-add', onClick: () => void cancelAdd() }, 'Cancel')))
    } else if (report.live && !report.activeId && report.accounts.length > 0) {
      parts.push(h('div', { class: 'acct-notice', role: 'note' },
        icon(ICONS.info),
        h('span', {}, 'Claude Code is signed in as ', h('strong', {}, report.live.email), ', which is not saved yet.'),
        h('button', { class: 'btn ghost small', type: 'button', id: 'accounts-save-live', onClick: () => void saveCurrentAccount() }, 'Save it')))
    }
    if (report.accounts.length === 0) parts.push(this.empty(report))
    else {
      parts.push(h('div', { class: 'acct-toolbar' },
        h('button', { class: 'btn primary small acct-inline-action', type: 'button', id: 'accounts-add', disabled: pending !== null, onClick: () => void addAccount() }, icon(ICONS.plus), 'Add account'),
        h('span', { class: 'spacer' }),
        h('span', { class: 'hint' }, `${report.accounts.length} saved · drag to reorder`)))
      parts.push(h('ul', { class: 'acct-cards', id: 'accounts-list', 'aria-label': 'Saved Claude accounts' }, ...report.accounts.map((account, index) => this.card(account, index, report, now))))
    }
    parts.push(...this.preferences(report))
    parts.push(h('p', { class: 'acct-footnote' }, 'Logins are encrypted with your system keystore and kept in Dawsha’s own folder. They never leave this computer, and Dawsha never signs an account out.'))
    return parts
  }

  private empty(report: AccountsReport): HTMLElement {
    const sample = (['blue', 'violet', 'green'] as const).map((color, index) => accountAvatar({ label: ['W', 'P', 'S'][index], email: '', color }, 'lg'))
    return h('div', { class: 'acct-empty', id: 'accounts-empty' },
      h('div', { class: 'acct-empty-avatars', 'aria-hidden': 'true' }, ...sample),
      h('h3', {}, 'Switch between Claude accounts'),
      h('p', {}, 'Save each Claude login once, then move between them from the limits menu in a click — handy when one account reaches its limit, or to keep work and personal apart.'),
      h('div', { class: 'acct-toolbar' },
        report.live
          ? h('button', { class: 'btn primary small acct-inline-action', type: 'button', id: 'accounts-save-current', onClick: () => void saveCurrentAccount() }, icon(ICONS.plus), `Save ${report.live.email}`)
          : null,
        h('button', { class: `btn ${report.live ? 'ghost' : 'primary'} small acct-inline-action`, type: 'button', id: 'accounts-add', disabled: report.pendingAdd !== null, onClick: () => void addAccount() }, icon(ICONS.plus), report.live ? 'Add another account' : 'Add account')))
  }

  private card(account: ClaudeAccount, index: number, report: AccountsReport, now: number): HTMLElement {
    const active = account.id === report.activeId
    const total = report.accounts.length
    const nameNode = this.renaming === account.id ? this.renameField(account) : h('span', { class: 'acct-card-name', title: accountName(account) }, accountName(account))
    const sub = [account.label.trim() ? account.email : null, account.plan, account.organizationName].filter(Boolean).join(' · ')
    const chips = [
      active ? h('span', { class: 'acct-chip active' }, icon(ICONS.check), 'Active') : null,
      account.needsLogin ? h('button', { class: 'acct-chip warn', type: 'button', title: 'The saved login stopped working. Sign in again to keep using this account.', onClick: () => void addAccount(account.id) }, 'Sign in again') : null,
      account.enabled ? null : h('span', { class: 'acct-chip', title: 'Not picked when Dawsha suggests or makes a switch' }, 'Paused')
    ]
    const more = iconButton(`More actions for ${accountName(account)}`, ICONS.more, () => undefined, 'small')
    more.addEventListener('click', () => this.menu(account, index, total, more))
    const card = h('li', {
      class: `acct-card${active ? ' active' : ''}${account.enabled ? '' : ' paused'}`,
      'data-account-id': account.id,
      draggable: this.renaming === account.id ? undefined : 'true'
    },
    accountAvatar(account, 'lg'),
    h('div', { class: 'acct-card-body' },
      h('div', { class: 'acct-card-head' }, nameNode, ...chips),
      sub ? h('div', { class: 'acct-card-sub' }, sub) : null,
      h('div', { class: 'acct-card-meters' },
        usageMeter(account.limits, 'five_hour', now),
        usageMeter(account.limits, 'seven_day', now),
        h('span', { class: 'acct-card-age' }, account.limits
          ? readingAge(account.limits, now)
          : this.settings?.fetchLimits ? 'Fetching limits…' : 'Limits show once this account has been active'))),
    h('div', { class: 'acct-card-actions' },
      active
        ? null
        : h('button', { class: 'btn ghost small', type: 'button', 'data-action': 'switch', disabled: report.pendingAdd !== null, onClick: () => void switchAccount(account.id) }, 'Switch'),
      more))
    this.dragHandlers(card, account.id, report)
    return card
  }

  private renameField(account: ClaudeAccount): HTMLElement {
    const input = h('input', { class: 'text-input acct-rename', id: `accounts-rename-${account.id}`, type: 'text', value: account.label, placeholder: account.email, maxlength: 40, 'aria-label': `Name for ${account.email}` })
    const finish = (save: boolean): void => {
      if (this.renaming !== account.id) return
      this.renaming = null
      if (save && input.value.trim() !== account.label) void api.accounts.update(account.id, { label: input.value.trim() }).then((result) => { if (!result.ok) toast(result.error) })
      this.render(true)
    }
    input.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') { event.preventDefault(); finish(true) }
      if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); finish(false) }
    })
    input.addEventListener('blur', () => finish(true))
    requestAnimationFrame(() => { input.focus(); input.select() })
    return input
  }

  private menu(account: ClaudeAccount, index: number, total: number, anchor: HTMLElement): void {
    const update = (patch: Parameters<typeof api.accounts.update>[1]): void => {
      void api.accounts.update(account.id, patch).then((result) => { if (!result.ok) toast(result.error) })
    }
    const move = (delta: number): void => {
      const ids = (accountsReport()?.accounts ?? []).map((item) => item.id)
      const from = ids.indexOf(account.id)
      const to = from + delta
      if (from < 0 || to < 0 || to >= ids.length) return
      ids.splice(to, 0, ...ids.splice(from, 1))
      void api.accounts.reorder(ids)
    }
    openContextMenu({
      x: 0, y: 0,
      anchor: anchor.getBoundingClientRect(),
      label: `Actions for ${accountName(account)}`,
      returnFocus: anchor,
      entries: [
        { label: 'Rename', run: () => { this.renaming = account.id; this.render(true) } },
        { heading: 'Colour' },
        ...ACCOUNT_COLORS.map((color) => ({ label: COLOR_NAMES[color], current: account.color === color, run: () => update({ color }) })),
        'separator',
        { label: 'Move up', disabled: index === 0, run: () => move(-1) },
        { label: 'Move down', disabled: index === total - 1, run: () => move(1) },
        {
          label: account.enabled ? 'Pause for automatic switching' : 'Include in automatic switching',
          detail: account.enabled ? 'Never suggested or picked near a limit' : 'Can be suggested or picked near a limit',
          run: () => update({ enabled: !account.enabled })
        },
        { label: 'Update login…', detail: 'Sign in again if this login stopped working', run: () => void addAccount(account.id) },
        'separator',
        { label: 'Remove…', run: () => void removeAccount(account) }
      ]
    })
  }

  private dragHandlers(card: HTMLElement, id: string, report: AccountsReport): void {
    const clear = (): void => card.classList.remove('drop-before', 'drop-after')
    card.addEventListener('dragstart', (event) => {
      this.dragId = id
      card.classList.add('dragging')
      event.dataTransfer?.setData('text/plain', id)
      if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move'
    })
    card.addEventListener('dragend', () => {
      this.dragId = null
      card.classList.remove('dragging')
    })
    card.addEventListener('dragover', (event) => {
      if (!this.dragId || this.dragId === id) return
      event.preventDefault()
      const box = card.getBoundingClientRect()
      const before = event.clientY < box.top + box.height / 2
      card.classList.toggle('drop-before', before)
      card.classList.toggle('drop-after', !before)
    })
    card.addEventListener('dragleave', clear)
    card.addEventListener('drop', (event) => {
      event.preventDefault()
      const before = card.classList.contains('drop-before')
      clear()
      const dragged = this.dragId
      if (!dragged || dragged === id) return
      const ids = report.accounts.map((account) => account.id).filter((item) => item !== dragged)
      const at = ids.indexOf(id) + (before ? 0 : 1)
      ids.splice(at, 0, dragged)
      void api.accounts.reorder(ids)
    })
  }

  private preferences(report: AccountsReport): HTMLElement[] {
    const s = this.settings
    if (!s) return []
    const off = s.nearLimit === 'off'
    const few = report.accounts.filter((account) => account.enabled).length < 2
    return [
      h('h3', { class: 'acct-prefs-title' }, 'Switching'),
      row('When an account nears its limit',
        choice('accounts-near-limit', 'When an account nears its limit', [['off', 'Do nothing'], ['suggest', 'Suggest a switch'], ['auto', 'Switch automatically']] as const, s.nearLimit, (nearLimit) => setAccountSettings({ nearLimit })),
        hint(s.nearLimit === 'auto'
          ? 'Dawsha moves to another account by itself and tells you, with Undo. With open tabs set to Ask, it suggests instead.'
          : 'Suggest shows a notice with a Switch button. Needs at least two saved accounts.'),
        few ? hint('Save another account for this to have somewhere to go.') : null),
      row('At',
        choice('accounts-threshold', 'Threshold', [[70, '70%'], [80, '80%'], [90, '90%'], [95, '95%']] as const, s.threshold, (threshold) => setAccountSettings({ threshold }), off),
        hint('How much of a limit is used before Dawsha acts.')),
      row('Watch',
        choice('accounts-window', 'Which limit to watch', [['five_hour', '5-hour'], ['seven_day', 'Weekly'], ['either', 'Either']] as const, s.window, (window) => setAccountSettings({ window }), off),
        hint('The limit window that counts.')),
      row('Move to',
        choice('accounts-pick', 'Which account to move to', [['headroom', 'Most room left'], ['order', 'Next in list']] as const, s.pickBy, (pickBy) => setAccountSettings({ pickBy }), off),
        hint('Most room uses each account’s last reading; an account you have not used yet counts as empty.')),
      row('Open Claude tabs on a switch',
        choice('accounts-open-tabs', 'Open Claude tabs on a switch', [['ask', 'Ask'], ['restart', 'Resume them'], ['leave', 'Leave running']] as const, s.openTabs, (openTabs) => setAccountSettings({ openTabs })),
        hint('Resume restarts each tab on the new account and continues its conversation. Left running, a tab moves over with its next message.')),
      row('Fetch limits for every account',
        toggle('accounts-fetch-limits', 'Fetch limits for every account', s.fetchLimits, (fetchLimits) => setAccountSettings({ fetchLimits })),
        hint('Asks Anthropic for each saved account’s 5-hour and weekly usage every few minutes, with that account’s own login, so limits show without Claude running. The active account’s login is only read, never renewed.')),
      row('Account switcher on the main screen',
        toggle('accounts-show-topbar', 'Show the account switcher on the main screen', s.showInTopbar, (showInTopbar) => setAccountSettings({ showInTopbar })),
        hint('The active account’s avatar and name next to Settings (at the sidebar foot in the Sidebar frame). Click it to switch.'))
    ]
  }
}
