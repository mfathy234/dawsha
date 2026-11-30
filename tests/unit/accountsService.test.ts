import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { claudeLoginPaths, fileCredentialStore, keychainCredentialStore, type ClaudeLoginPaths, type CredentialStore } from '../../src/main/accounts/liveLogin'
import { ADD_TIMEOUT_MS, AccountsService } from '../../src/main/accounts/service'
import { AccountVault, accountId, type Cipher } from '../../src/main/accounts/vault'

/** Reversible and obviously not plaintext, so a test can tell the vault never writes a login in the clear. */
const fakeCipher = (available = true): Cipher => ({
  available: () => available,
  encrypt: (text) => Buffer.from(Buffer.from(text, 'utf8').toString('base64').split('').reverse().join(''), 'utf8'),
  decrypt: (data) => Buffer.from(data.toString('utf8').split('').reverse().join(''), 'base64').toString('utf8')
})

const oauth = (email: string, extra: Record<string, unknown> = {}): Record<string, unknown> => ({
  emailAddress: email,
  organizationUuid: `org-${email}`,
  organizationName: `${email.split('@')[0]}'s Org`,
  subscriptionType: 'max',
  ...extra
})

const creds = (token: string): string => JSON.stringify({ claudeAiOauth: { accessToken: `a-${token}`, refreshToken: `r-${token}`, expiresAt: 1 } })

describe('AccountsService', () => {
  let root: string
  let paths: ClaudeLoginPaths
  let credentials: CredentialStore
  let clock: number

  const signIn = (email: string, token: string, rest: Record<string, unknown> = { projects: { '/x': { allowedTools: [] } }, numStartups: 7 }): void => {
    writeFileSync(paths.configJson, JSON.stringify({ ...rest, oauthAccount: oauth(email) }, null, 2))
    writeFileSync(paths.credentials, creds(token))
  }
  const config = (): Record<string, unknown> => JSON.parse(readFileSync(paths.configJson, 'utf8'))
  const liveCreds = (): string | null => (existsSync(paths.credentials) ? readFileSync(paths.credentials, 'utf8') : null)
  const make = (cipher = fakeCipher(), store: CredentialStore = credentials): AccountsService =>
    new AccountsService({ vault: new AccountVault(join(root, 'vault'), cipher), credentials: store, paths, unsupported: null, now: () => clock })

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'dawsha-accounts-'))
    paths = claudeLoginPaths({ DAWSHA_CLAUDE_HOME: root }, root)
    credentials = fileCredentialStore(paths.credentials)
    clock = 1_000_000
  })

  afterEach(() => rmSync(root, { recursive: true, force: true }))

  it('saves the current login encrypted and reports it as active', async () => {
    signIn('work@acme.com', 'w1')
    const service = make()
    await service.init()
    const result = await service.saveCurrent()
    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.report.accounts).toHaveLength(1)
    expect(result.report.accounts[0]).toMatchObject({ email: 'work@acme.com', plan: 'Max', organizationName: "work's Org", enabled: true })
    expect(result.report.activeId).toBe(accountId('work@acme.com', 'org-work@acme.com'))
    // No file in the vault holds the token in the clear, and the index holds no secret at all.
    for (const file of readdirSync(join(root, 'vault'))) expect(readFileSync(join(root, 'vault', file), 'utf8')).not.toContain('r-w1')
    expect(readFileSync(join(root, 'vault', 'index.json'), 'utf8')).not.toContain('accessToken')
  })

  it('refuses to save when the keystore cannot encrypt', async () => {
    signIn('work@acme.com', 'w1')
    const service = make(fakeCipher(false))
    await service.init()
    const result = await service.saveCurrent()
    expect(result.ok).toBe(false)
    expect(existsSync(join(root, 'vault'))).toBe(false)
  })

  it('switches the credential and only the oauthAccount key, keeping the rest of the config', async () => {
    signIn('me@gmail.com', 'p1')
    const service = make()
    await service.init()
    await service.saveCurrent()
    signIn('work@acme.com', 'w1')
    await service.saveCurrent()
    const personal = accountId('me@gmail.com', 'org-me@gmail.com')

    const result = await service.switchTo(personal)
    expect(result.ok).toBe(true)
    expect(liveCreds()).toBe(creds('p1'))
    const after = config()
    expect((after.oauthAccount as Record<string, unknown>).emailAddress).toBe('me@gmail.com')
    expect(after.projects).toEqual({ '/x': { allowedTools: [] } })
    expect(after.numStartups).toBe(7)
    if (result.ok) expect(result.report.activeId).toBe(personal)
  })

  it('keeps the rotated token of the account it leaves', async () => {
    signIn('work@acme.com', 'w1')
    const service = make()
    await service.init()
    await service.saveCurrent()
    signIn('me@gmail.com', 'p1')
    await service.saveCurrent()
    const work = accountId('work@acme.com', 'org-work@acme.com')
    const personal = accountId('me@gmail.com', 'org-me@gmail.com')
    await service.switchTo(work)
    // Claude Code refreshed the token while working: the saved copy (w1) is now stale.
    writeFileSync(paths.credentials, creds('w2'))
    await service.switchTo(personal)
    await service.switchTo(work)
    expect(liveCreds()).toBe(creds('w2'))
  })

  it('puts the previous login back when the new one cannot be written', async () => {
    signIn('work@acme.com', 'w1')
    let failWrites = false
    const flaky: CredentialStore = {
      read: () => credentials.read(),
      clear: () => credentials.clear(),
      write: async (text) => {
        if (failWrites && text.includes('p1')) throw new Error('disk full')
        await credentials.write(text)
      }
    }
    const service = make(fakeCipher(), flaky)
    await service.init()
    await service.saveCurrent()
    signIn('me@gmail.com', 'p1')
    await service.saveCurrent()
    await service.switchTo(accountId('work@acme.com', 'org-work@acme.com'))
    failWrites = true
    const result = await service.switchTo(accountId('me@gmail.com', 'org-me@gmail.com'))
    expect(result.ok).toBe(false)
    if (!result.ok) expect(result.error).toMatch(/previous login was put back/)
    expect(liveCreds()).toBe(creds('w1'))
    expect((config().oauthAccount as Record<string, unknown>).emailAddress).toBe('work@acme.com')
  })

  it('runs one change at a time', async () => {
    signIn('a@x.com', 'a1')
    const service = make()
    await service.init()
    await service.saveCurrent()
    signIn('b@x.com', 'b1')
    await service.saveCurrent()
    const a = accountId('a@x.com', 'org-a@x.com')
    const b = accountId('b@x.com', 'org-b@x.com')
    const results = await Promise.all([service.switchTo(a), service.switchTo(b), service.switchTo(a)])
    expect(results.every((result) => result.ok)).toBe(true)
    expect(liveCreds()).toBe(creds('a1'))
  })

  it('adds an account: moves the login aside, then saves the new one when it appears', async () => {
    signIn('work@acme.com', 'w1')
    const service = make()
    await service.init()
    const begun = await service.beginAdd()
    expect(begun.ok).toBe(true)
    if (begun.ok) expect(begun.report.pendingAdd).not.toBeNull()
    expect(liveCreds()).toBeNull()
    expect(config().oauthAccount).toBeUndefined()
    expect(config().numStartups).toBe(7)
    // The person signs in in the Claude tab.
    signIn('me@gmail.com', 'p1', config())
    await service.poll()
    const report = await service.report()
    expect(report.pendingAdd).toBeNull()
    expect(report.accounts.map((account) => account.email).sort()).toEqual(['me@gmail.com', 'work@acme.com'])
    expect(report.activeId).toBe(accountId('me@gmail.com', 'org-me@gmail.com'))
  })

  it('cancelling an add with no login puts the previous login back', async () => {
    signIn('work@acme.com', 'w1')
    const service = make()
    await service.init()
    await service.beginAdd()
    const result = await service.cancelAdd()
    expect(result.ok).toBe(true)
    expect(liveCreds()).toBe(creds('w1'))
    expect((config().oauthAccount as Record<string, unknown>).emailAddress).toBe('work@acme.com')
  })

  it('an add nobody finishes is undone after the timeout', async () => {
    signIn('work@acme.com', 'w1')
    const service = make()
    await service.init()
    await service.beginAdd()
    clock += ADD_TIMEOUT_MS + 1
    await service.poll()
    expect((await service.report()).pendingAdd).toBeNull()
    expect(liveCreds()).toBe(creds('w1'))
  })

  it('corrects a session that writes the old account back into the config right after a switch', async () => {
    signIn('work@acme.com', 'w1')
    const service = make()
    await service.init()
    await service.saveCurrent()
    signIn('me@gmail.com', 'p1')
    await service.saveCurrent()
    const work = accountId('work@acme.com', 'org-work@acme.com')
    await service.switchTo(work)
    // A running Claude session saves its in-memory config, old account included; the credential stays the new one.
    writeFileSync(paths.configJson, JSON.stringify({ ...config(), oauthAccount: oauth('me@gmail.com') }))
    await service.poll()
    expect((config().oauthAccount as Record<string, unknown>).emailAddress).toBe('work@acme.com')
  })

  it('removing the active account only forgets the saved copy', async () => {
    signIn('work@acme.com', 'w1')
    const service = make()
    await service.init()
    await service.saveCurrent()
    const result = await service.remove(accountId('work@acme.com', 'org-work@acme.com'))
    expect(result.ok).toBe(true)
    if (result.ok) expect(result.report.accounts).toHaveLength(0)
    expect(liveCreds()).toBe(creds('w1'))
  })

  it('only keeps limits reported after the account became active', async () => {
    signIn('a@x.com', 'a1')
    const service = make()
    await service.init()
    await service.saveCurrent()
    signIn('b@x.com', 'b1')
    await service.saveCurrent()
    const a = accountId('a@x.com', 'org-a@x.com')
    clock += 1000
    await service.switchTo(a)
    const window = { key: 'five_hour', label: '5h', percent: 40, resetsAt: null }
    service.recordStatus([{ rateLimits: [window], receivedAt: clock - 500 } as never])
    expect(service.currentLimits()).toBeNull()
    service.recordStatus([{ rateLimits: [window], receivedAt: clock + 10 } as never])
    expect(service.currentLimits()?.windows[0].percent).toBe(40)
  })
})

describe('claudeLoginPaths', () => {
  it('mirrors Claude Code: config in home, credentials in ~/.claude', () => {
    expect(claudeLoginPaths({}, '/home/u')).toEqual({ configJson: join('/home/u', '.claude.json'), credentials: join('/home/u', '.claude', '.credentials.json') })
  })

  it('keeps both files in CLAUDE_CONFIG_DIR', () => {
    expect(claudeLoginPaths({ CLAUDE_CONFIG_DIR: '/cfg' }, '/home/u')).toEqual({ configJson: join('/cfg', '.claude.json'), credentials: join('/cfg', '.credentials.json') })
  })
})

describe('keychainCredentialStore', () => {
  it('writes the secret in hex on stdin, never in argv', async () => {
    const calls: { args: string[]; input?: string }[] = []
    const store = keychainCredentialStore(async (args, input) => {
      calls.push({ args, input })
      return { code: 0, stdout: '' }
    }, 'me')
    await store.write('{"secret":"tok"}')
    expect(calls[0].args).toEqual(['-i'])
    expect(calls[0].args.join(' ')).not.toContain('tok')
    expect(calls[0].input).toContain(Buffer.from('{"secret":"tok"}').toString('hex'))
    expect(calls[0].input).toContain('"Claude Code-credentials"')
  })

  it('reads null when the item does not exist', async () => {
    const store = keychainCredentialStore(async () => ({ code: 44, stdout: '' }), 'me')
    expect(await store.read()).toBeNull()
  })
})
