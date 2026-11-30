import { describe, expect, it } from 'vitest'
import { decideRotation, pickNextAccount, usedPercent } from '../../src/shared/accountRotation'
import { DEFAULT_ACCOUNT_SETTINGS, accountInitials, sanitizeAccountSettings, type AccountSettings, type ClaudeAccount } from '../../src/shared/accounts'
import type { AgentLimitEntry } from '../../src/shared/agentLimits'
import { defaultSettings, migrateSettings } from '../../src/shared/settingsSchema'

const NOW = 10_000_000

const limits = (five: number, week = 0, resetsAt: number | null = NOW + 60_000): AgentLimitEntry => ({
  at: NOW - 1000,
  windows: [
    { key: 'five_hour', label: '5h', percent: five, resetsAt },
    { key: 'seven_day', label: '7d', percent: week, resetsAt: NOW + 86_400_000 }
  ]
})

const account = (id: string, entry: AgentLimitEntry | null, extra: Partial<ClaudeAccount> = {}): ClaudeAccount => ({
  id, email: `${id}@x.com`, organizationName: null, plan: 'Max', label: '', color: 'blue', enabled: true, addedAt: 0, lastUsedAt: null, limits: entry, needsLogin: false, ...extra
})

const settings = (patch: Partial<AccountSettings> = {}): AccountSettings => ({ ...DEFAULT_ACCOUNT_SETTINGS, ...patch })

describe('usedPercent', () => {
  it('takes the highest watched window and treats a passed reset as empty', () => {
    expect(usedPercent(limits(40, 70), settings(), NOW)).toBe(70)
    expect(usedPercent(limits(40, 70), settings({ window: 'five_hour' }), NOW)).toBe(40)
    expect(usedPercent(limits(99, 0, NOW - 1), settings({ window: 'five_hour' }), NOW)).toBe(0)
    expect(usedPercent(null, settings(), NOW)).toBe(0)
  })
})

describe('pickNextAccount', () => {
  const accounts = [account('a', limits(95)), account('b', limits(60)), account('c', limits(20)), account('d', null, { enabled: false })]

  it('picks the most room, skipping the active and paused accounts', () => {
    expect(pickNextAccount({ accounts, activeId: 'a', settings: settings(), now: NOW })?.id).toBe('c')
  })

  it('in list order, takes the next one after the active account, wrapping', () => {
    expect(pickNextAccount({ accounts, activeId: 'a', settings: settings({ pickBy: 'order' }), now: NOW })?.id).toBe('b')
    expect(pickNextAccount({ accounts, activeId: 'c', settings: settings({ pickBy: 'order' }), now: NOW })?.id).toBe('b')
  })

  it('returns null when every other account is over the threshold', () => {
    expect(pickNextAccount({ accounts: [account('a', limits(95)), account('b', limits(92))], activeId: 'a', settings: settings(), now: NOW })).toBeNull()
  })
})

describe('decideRotation', () => {
  const accounts = [account('a', null, { label: 'Work' }), account('b', limits(10), { label: 'Personal' })]

  it('suggests a switch at the threshold, with a plain sentence', () => {
    const decision = decideRotation({ accounts, activeId: 'a', current: limits(91), settings: settings(), now: NOW })
    expect(decision).toMatchObject({ action: 'suggest', fromId: 'a', toId: 'b', windowKey: 'five_hour' })
    if (decision.action !== 'none') expect(decision.message).toBe('Work is at 91% of its 5-hour limit. Personal has the most room (10% used).')
  })

  it('switches in automatic mode, and does nothing when off or under the threshold', () => {
    expect(decideRotation({ accounts, activeId: 'a', current: limits(91), settings: settings({ nearLimit: 'auto' }), now: NOW }).action).toBe('switch')
    expect(decideRotation({ accounts, activeId: 'a', current: limits(91), settings: settings({ nearLimit: 'off' }), now: NOW }).action).toBe('none')
    expect(decideRotation({ accounts, activeId: 'a', current: limits(85), settings: settings(), now: NOW }).action).toBe('none')
  })

  it('ignores a window that has already reset', () => {
    expect(decideRotation({ accounts, activeId: 'a', current: limits(99, 0, NOW - 1), settings: settings({ window: 'five_hour' }), now: NOW }).action).toBe('none')
  })
})

describe('account settings', () => {
  it('defaults to suggesting at 90% and asking about open tabs', () => {
    expect(defaultSettings().accounts).toEqual(DEFAULT_ACCOUNT_SETTINGS)
    expect(migrateSettings({}).accounts).toEqual(DEFAULT_ACCOUNT_SETTINGS)
  })

  it('cleans bad values and clamps the threshold', () => {
    expect(sanitizeAccountSettings({ nearLimit: 'always', threshold: 12, window: 'monthly', openTabs: 'restart', showInTopbar: false })).toEqual({
      ...DEFAULT_ACCOUNT_SETTINGS, threshold: 50, openTabs: 'restart', showInTopbar: false
    })
  })

  it('makes initials from the label, else the email name', () => {
    expect(accountInitials({ label: 'Work laptop', email: 'x@y.z' })).toBe('WL')
    expect(accountInitials({ label: '', email: 'mohamed.h@y.z' })).toBe('MH')
    expect(accountInitials({ label: '', email: 'sam@y.z' })).toBe('S')
  })
})
