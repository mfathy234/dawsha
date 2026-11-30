import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { claudeLoginPaths, fileCredentialStore, type ClaudeLoginPaths, type CredentialStore } from '../../src/main/accounts/liveLogin'
import { AccountsService, type UsageClient } from '../../src/main/accounts/service'
import { parseUsage, refreshCredentials } from '../../src/main/accounts/usageApi'
import { AccountVault, accountId, type Cipher } from '../../src/main/accounts/vault'

const fakeCipher: Cipher = {
  available: () => true,
  encrypt: (text) => Buffer.from(Buffer.from(text, 'utf8').toString('base64'), 'utf8'),
  decrypt: (data) => Buffer.from(data.toString('utf8'), 'base64').toString('utf8')
}

const HOUR = 3_600_000

const oauth = (email: string): Record<string, unknown> => ({ emailAddress: email, organizationUuid: `org-${email}`, subscriptionType: 'max' })
const tokenCreds = (token: string, expiresAt: number): string => JSON.stringify({ claudeAiOauth: { accessToken: `a-${token}`, refreshToken: `r-${token}`, expiresAt } })

describe('fetching limits for saved accounts', () => {
  let root: string
  let paths: ClaudeLoginPaths
  let credentials: CredentialStore
  let clock: number

  const signIn = (email: string, token: string, expiresAt: number): void => {
    writeFileSync(paths.configJson, JSON.stringify({ oauthAccount: oauth(email) }))
    writeFileSync(paths.credentials, tokenCreds(token, expiresAt))
  }
  const reply = (percent: number) => ({ ok: true as const, limits: { at: clock, windows: [{ key: 'five_hour', label: '5-hour', percent, resetsAt: null }] } })

  /** Saves an inactive account (saved@) and an active one (live@), with the given access-token expiries. */
  async function twoAccounts(usage: UsageClient, inactiveExpiresAt: number, activeExpiresAt: number): Promise<{ service: AccountsService; active: string; inactive: string }> {
    const service = new AccountsService({ vault: new AccountVault(join(root, 'vault'), fakeCipher), credentials, paths, unsupported: null, now: () => clock, usage })
    await service.init()
    signIn('saved@x.com', 's1', inactiveExpiresAt)
    await service.saveCurrent()
    signIn('live@x.com', 'l1', activeExpiresAt)
    await service.saveCurrent()
    return { service, active: accountId('live@x.com', 'org-live@x.com'), inactive: accountId('saved@x.com', 'org-saved@x.com') }
  }

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'dawsha-accounts-usage-'))
    paths = claudeLoginPaths({ DAWSHA_CLAUDE_HOME: root }, root)
    credentials = fileCredentialStore(paths.credentials)
    clock = 10 * HOUR
  })

  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('reads the active account with its live token and never refreshes it, even when expired', async () => {
    const refreshed: string[] = []
    const asked: string[] = []
    const usage: UsageClient = {
      fetchUsage: async (token) => { asked.push(token); return reply(40) },
      refresh: async (creds) => { refreshed.push(creds); return { ok: false, reason: 'failed' } }
    }
    const { service, active } = await twoAccounts(usage, clock + HOUR, clock - 1)
    await service.refreshLimits()
    expect(asked).toEqual(['a-s1'])
    expect(refreshed.some((creds) => creds.includes('r-l1'))).toBe(false)
    expect((await service.report()).accounts.find((account) => account.id === active)?.limits).toBeNull()
    // Claude Code's own credential is untouched.
    expect(readFileSync(paths.credentials, 'utf8')).toBe(tokenCreds('l1', clock - 1))
  })

  it('fetches the active account while its live token is valid', async () => {
    const usage: UsageClient = { fetchUsage: async (token) => reply(token === 'a-l1' ? 63 : 5), refresh: async () => ({ ok: false, reason: 'failed' }) }
    const { service, active } = await twoAccounts(usage, clock + HOUR, clock + HOUR)
    await service.refreshLimits()
    expect(service.currentLimits()?.windows[0].percent).toBe(63)
    expect((await service.report()).accounts.find((account) => account.id === active)?.limits?.windows[0].percent).toBe(63)
  })

  it('refreshes an expired saved login, stores the rotated one first, then fetches with it', async () => {
    const asked: string[] = []
    const usage: UsageClient = {
      fetchUsage: async (token) => { asked.push(token); return reply(token === 'a-s2' ? 12 : 55) },
      refresh: async () => ({ ok: true, credentials: tokenCreds('s2', clock + HOUR) })
    }
    const { service, inactive } = await twoAccounts(usage, clock - 1, clock + HOUR)
    await service.refreshLimits()
    expect([...asked].sort()).toEqual(['a-l1', 'a-s2'])
    expect((await service.report()).accounts.find((account) => account.id === inactive)?.limits?.windows[0].percent).toBe(12)
    // A later switch applies the rotated login, never the spent one.
    await service.switchTo(inactive)
    expect(readFileSync(paths.credentials, 'utf8')).toBe(tokenCreds('s2', clock + HOUR))
  })

  it('marks a saved login whose refresh token was refused as needing a sign-in', async () => {
    const usage: UsageClient = { fetchUsage: async () => reply(10), refresh: async () => ({ ok: false, reason: 'dead' }) }
    const { service, inactive } = await twoAccounts(usage, clock - 1, clock + HOUR)
    await service.refreshLimits()
    expect((await service.report()).accounts.find((account) => account.id === inactive)?.needsLogin).toBe(true)
  })

  it('tries again at once when the credential could not be read, instead of waiting a minute', async () => {
    let calls = 0
    const usage: UsageClient = { fetchUsage: async () => { calls++; return reply(20) }, refresh: async () => ({ ok: false, reason: 'failed' }) }
    const { service, active } = await twoAccounts(usage, clock + HOUR, clock + HOUR)
    // Claude is rewriting its credential: the read finds no token.
    writeFileSync(paths.credentials, '{"claudeAiOauth":')
    await service.refreshLimits(true)
    expect(calls).toBe(1)
    writeFileSync(paths.credentials, tokenCreds('l1', clock + HOUR))
    await service.refreshLimits(true)
    expect(calls).toBe(2)
    expect((await service.report()).accounts.find((account) => account.id === active)?.limits?.windows[0].percent).toBe(20)
  })

  it('sends nothing more for a login that was refused', async () => {
    let refreshes = 0
    const usage: UsageClient = { fetchUsage: async () => reply(10), refresh: async () => { refreshes++; return { ok: false, reason: 'dead' } } }
    const { service } = await twoAccounts(usage, clock - 1, clock + HOUR)
    await service.refreshLimits()
    clock += 10 * 60_000
    await service.refreshLimits()
    expect(refreshes).toBe(1)
  })

  it('asks again only after the interval, and at most once a minute when the switcher is opened', async () => {
    let calls = 0
    const usage: UsageClient = { fetchUsage: async () => { calls++; return reply(10) }, refresh: async () => ({ ok: false, reason: 'failed' }) }
    const { service } = await twoAccounts(usage, clock + HOUR, clock + HOUR)
    await service.refreshLimits()
    expect(calls).toBe(2)
    await service.refreshLimits(true)
    expect(calls).toBe(2)
    clock += 61_000
    await service.refreshLimits(true)
    expect(calls).toBe(4)
  })
})

describe('usage API', () => {
  it('turns utilization and resets_at into percent windows', () => {
    const parsed = parseUsage({ five_hour: { utilization: 42.5, resets_at: '2026-11-30T18:00:00Z' }, seven_day: { utilization: 7, resets_at: null }, seven_day_opus: null }, 1000)
    expect(parsed).toEqual({
      at: 1000,
      windows: [
        { key: 'five_hour', label: '5-hour', percent: 42.5, resetsAt: Date.parse('2026-11-30T18:00:00Z') },
        { key: 'seven_day', label: 'Weekly', percent: 7, resetsAt: null }
      ]
    })
    expect(parseUsage({}, 1)).toBeNull()
  })

  it('refreshes with the saved refresh token and keeps the other credential fields', async () => {
    let sent: Record<string, unknown> = {}
    const fake = async (_url: string, init: { body?: string }) => {
      sent = JSON.parse(init.body ?? '{}')
      return { status: 200, json: async () => ({ access_token: 'new-a', refresh_token: 'new-r', expires_in: 3600 }) }
    }
    const result = await refreshCredentials(fake, JSON.stringify({ claudeAiOauth: { accessToken: 'old-a', refreshToken: 'old-r', expiresAt: 1, subscriptionType: 'max' } }), () => 5000)
    expect(sent).toMatchObject({ grant_type: 'refresh_token', refresh_token: 'old-r' })
    expect(result.ok).toBe(true)
    if (result.ok) expect(JSON.parse(result.credentials).claudeAiOauth).toEqual({ accessToken: 'new-a', refreshToken: 'new-r', expiresAt: 5000 + HOUR, subscriptionType: 'max' })
  })

  it('reports a refused refresh token as dead', async () => {
    const fake = async () => ({ status: 400, json: async () => ({ error: 'invalid_grant' }) })
    expect(await refreshCredentials(fake, JSON.stringify({ claudeAiOauth: { refreshToken: 'r' } }))).toEqual({ ok: false, reason: 'dead' })
  })
})
