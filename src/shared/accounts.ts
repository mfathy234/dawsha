import type { AgentLimitEntry } from './agentLimits'

/** Colours an account can wear. Each maps to a `--acct-<name>` token in styles.css, tuned for light and dark themes. */
export const ACCOUNT_COLORS = ['blue', 'violet', 'green', 'amber', 'rose', 'teal', 'slate'] as const
export type AccountColor = (typeof ACCOUNT_COLORS)[number]

export const isAccountColor = (value: unknown): value is AccountColor => typeof value === 'string' && (ACCOUNT_COLORS as readonly string[]).includes(value)

export const MAX_ACCOUNTS = 24
export const MAX_LABEL = 40

/** A saved Claude login as the page sees it. The login itself never leaves the main process. */
export interface ClaudeAccount {
  id: string
  email: string
  organizationName: string | null
  plan: string | null
  /** The name the person gave it; empty means "use the email". */
  label: string
  color: AccountColor
  /** Off: kept, but never picked when Dawsha suggests or makes a switch. */
  enabled: boolean
  addedAt: number
  lastUsedAt: number | null
  /** The account's latest limits: fetched from Anthropic, or reported by Claude while it was active. */
  limits: AgentLimitEntry | null
  /** Its saved login stopped working (the refresh token was refused): it needs Update login. */
  needsLogin: boolean
}

/** Who Claude Code is signed in as right now, read from its own config. */
export interface LiveIdentity {
  email: string
  organizationName: string | null
  plan: string | null
}

export interface PendingAdd {
  startedAt: number
  /** Set when the person is renewing the login of an account they already saved. */
  replaceId: string | null
}

export interface AccountsReport {
  /** False when this computer cannot encrypt saved logins (or the platform is not supported); `reason` says why. */
  available: boolean
  reason: string | null
  accounts: ClaudeAccount[]
  /** The saved account Claude Code is signed in with now, if any. */
  activeId: string | null
  live: LiveIdentity | null
  /** Since when the active account has been active: limits reported before this belong to someone else. */
  activeSince: number
  pendingAdd: PendingAdd | null
}

export type AccountsResult = { ok: true; report: AccountsReport; message?: string } | { ok: false; error: string; report?: AccountsReport }

export interface AccountPatch {
  label?: string
  color?: AccountColor
  enabled?: boolean
}

/** Pushed when Dawsha thinks it is time to move to another account. */
export interface AccountSuggestion {
  fromId: string
  toId: string
  /** The plain sentence the toast shows. */
  message: string
  /** True when Dawsha already switched (automatic mode) and only tells the person. */
  switched: boolean
}

export interface AccountsApi {
  list(): Promise<AccountsReport>
  saveCurrent(): Promise<AccountsResult>
  switchTo(id: string): Promise<AccountsResult>
  update(id: string, patch: AccountPatch): Promise<AccountsResult>
  reorder(ids: string[]): Promise<AccountsResult>
  remove(id: string): Promise<AccountsResult>
  /** Fetches every account's limits now (throttled in main); resolves with the fresh report. */
  refreshLimits(): Promise<AccountsReport | null>
  beginAdd(replaceId?: string | null): Promise<AccountsResult>
  cancelAdd(): Promise<AccountsResult>
  onChanged(listener: (report: AccountsReport) => void): () => void
  onSuggestion(listener: (suggestion: AccountSuggestion) => void): () => void
}

export const ACCOUNTS_IPC = {
  list: 'accounts:list',
  saveCurrent: 'accounts:save-current',
  switchTo: 'accounts:switch',
  update: 'accounts:update',
  reorder: 'accounts:reorder',
  remove: 'accounts:remove',
  beginAdd: 'accounts:begin-add',
  cancelAdd: 'accounts:cancel-add',
  refreshLimits: 'accounts:refresh-limits',
  changed: 'accounts:changed',
  suggestion: 'accounts:suggestion'
} as const

export type NearLimitAction = 'off' | 'suggest' | 'auto'
export type LimitWindowChoice = 'five_hour' | 'seven_day' | 'either'
export type PickAccountBy = 'headroom' | 'order'
export type OpenTabsOnSwitch = 'ask' | 'restart' | 'leave'

/** Settings > Accounts. */
export interface AccountSettings {
  nearLimit: NearLimitAction
  /** Percent of a window at which Dawsha suggests (or makes) a switch. */
  threshold: number
  window: LimitWindowChoice
  pickBy: PickAccountBy
  openTabs: OpenTabsOnSwitch
  /** Show the account switcher button on the main screen (top bar, or sidebar foot in the Sidebar frame). */
  showInTopbar: boolean
  /** Ask Anthropic for every saved account's 5-hour and weekly usage, so limits show without Claude running. */
  fetchLimits: boolean
}

export const DEFAULT_ACCOUNT_SETTINGS: AccountSettings = {
  nearLimit: 'suggest',
  threshold: 90,
  window: 'either',
  pickBy: 'headroom',
  openTabs: 'ask',
  showInTopbar: true,
  fetchLimits: true
}

const pick = <T extends string>(value: unknown, options: readonly T[], fallback: T): T => (typeof value === 'string' && (options as readonly string[]).includes(value) ? (value as T) : fallback)

export function sanitizeAccountSettings(value: unknown): AccountSettings {
  const raw = typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : {}
  const d = DEFAULT_ACCOUNT_SETTINGS
  const threshold = typeof raw.threshold === 'number' && Number.isFinite(raw.threshold) ? Math.round(Math.min(99, Math.max(50, raw.threshold))) : d.threshold
  return {
    nearLimit: pick(raw.nearLimit, ['off', 'suggest', 'auto'] as const, d.nearLimit),
    threshold,
    window: pick(raw.window, ['five_hour', 'seven_day', 'either'] as const, d.window),
    pickBy: pick(raw.pickBy, ['headroom', 'order'] as const, d.pickBy),
    openTabs: pick(raw.openTabs, ['ask', 'restart', 'leave'] as const, d.openTabs),
    showInTopbar: typeof raw.showInTopbar === 'boolean' ? raw.showInTopbar : d.showInTopbar,
    fetchLimits: typeof raw.fetchLimits === 'boolean' ? raw.fetchLimits : d.fetchLimits
  }
}

/** What to call an account in one line: its label, or the email. */
export const accountName = (account: Pick<ClaudeAccount, 'label' | 'email'>): string => account.label.trim() || account.email

/** One or two letters for the avatar: from the label when there is one, otherwise from the email's name part. */
export function accountInitials(account: Pick<ClaudeAccount, 'label' | 'email'>): string {
  const source = account.label.trim() || account.email.split('@')[0] || '?'
  const words = source.split(/[\s._-]+/).filter(Boolean)
  const letters = words.length > 1 ? words[0][0] + words[1][0] : source.slice(0, 1)
  return letters.toUpperCase()
}

export const cleanLabel = (value: unknown): string | null =>
  typeof value === 'string' && !/[\x00-\x1f]/.test(value) ? value.trim().slice(0, MAX_LABEL) : null
