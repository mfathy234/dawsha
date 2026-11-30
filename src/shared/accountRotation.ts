import type { AccountSettings, ClaudeAccount } from './accounts'
import { accountName } from './accounts'
import type { AgentLimitEntry } from './agentLimits'

export interface RotationInput {
  accounts: readonly ClaudeAccount[]
  activeId: string | null
  /** The active account's current reading (fresher than what is saved on the account). */
  current: AgentLimitEntry | null
  settings: AccountSettings
  now: number
}

export type RotationDecision =
  | { action: 'none' }
  | { action: 'suggest' | 'switch'; fromId: string; toId: string; windowKey: string; percent: number; resetsAt: number | null; message: string }

const WATCHED = ['five_hour', 'seven_day']

/** The windows the setting watches. */
const watched = (settings: AccountSettings): string[] => (settings.window === 'either' ? WATCHED : [settings.window])

/**
 * How used an account is, by the windows the setting watches: the highest percentage among them. A window whose reset
 * time has passed counts as empty, and an account with no reading at all counts as empty too (it has not been used).
 */
export function usedPercent(entry: AgentLimitEntry | null, settings: AccountSettings, now: number): number {
  if (!entry) return 0
  const keys = watched(settings)
  let used = 0
  for (const window of entry.windows) {
    if (!keys.includes(window.key) || !Number.isFinite(window.percent)) continue
    if (window.resetsAt !== null && window.resetsAt <= now) continue
    used = Math.max(used, window.percent)
  }
  return used
}

/** The account to move to, or null when none has more room than the threshold allows. */
export function pickNextAccount(input: Omit<RotationInput, 'current'>): ClaudeAccount | null {
  const { accounts, activeId, settings, now } = input
  const candidates = accounts
    .filter((account) => account.enabled && !account.needsLogin && account.id !== activeId)
    .map((account, index) => ({ account, index, used: usedPercent(account.limits, settings, now) }))
    .filter((entry) => entry.used < settings.threshold)
  if (candidates.length === 0) return null
  if (settings.pickBy === 'headroom') candidates.sort((a, b) => a.used - b.used || a.index - b.index)
  else {
    // List order, starting after the active account and wrapping around.
    const activeIndex = accounts.findIndex((account) => account.id === activeId)
    const distance = (index: number): number => (index - activeIndex + accounts.length) % accounts.length
    candidates.sort((a, b) => distance(accounts.indexOf(a.account)) - distance(accounts.indexOf(b.account)))
  }
  return candidates[0].account
}

/** Whether the active account has reached the threshold, and where to go. Pure: the caller decides how often to ask. */
export function decideRotation(input: RotationInput): RotationDecision {
  const { accounts, activeId, current, settings, now } = input
  if (settings.nearLimit === 'off' || !activeId || !current) return { action: 'none' }
  const active = accounts.find((account) => account.id === activeId)
  if (!active) return { action: 'none' }
  const keys = watched(settings)
  const hot = current.windows
    .filter((window) => keys.includes(window.key) && Number.isFinite(window.percent) && (window.resetsAt === null || window.resetsAt > now))
    .sort((a, b) => b.percent - a.percent)[0]
  if (!hot || hot.percent < settings.threshold) return { action: 'none' }
  const target = pickNextAccount({ accounts, activeId, settings, now })
  if (!target) return { action: 'none' }
  const windowName = hot.key === 'five_hour' ? '5-hour' : 'weekly'
  const targetUsed = Math.round(usedPercent(target.limits, settings, now))
  const room = target.limits ? `${targetUsed}% used` : 'not used yet'
  const why = settings.pickBy === 'headroom' ? 'has the most room' : 'is next in your list'
  const message = `${accountName(active)} is at ${Math.round(hot.percent)}% of its ${windowName} limit. ${accountName(target)} ${why} (${room}).`
  return { action: settings.nearLimit === 'auto' ? 'switch' : 'suggest', fromId: active.id, toId: target.id, windowKey: hot.key, percent: hot.percent, resetsAt: hot.resetsAt, message }
}
