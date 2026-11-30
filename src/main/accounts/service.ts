import { accountName, MAX_ACCOUNTS, type AccountPatch, type AccountsReport, type AccountsResult, type ClaudeAccount } from '../../shared/accounts'
import type { AgentLimitEntry } from '../../shared/agentLimits'
import type { StatusInfo } from '../../shared/types'
import { identityOf, readOauthAccount, writeOauthAccount, type ClaudeLoginPaths, type CredentialStore, type OauthAccount } from './liveLogin'
import { accountId, type AccountVault, type SavedLogin, type StoredAccount } from './vault'
import { accessExpired, oauthFields, type RefreshOutcome, type UsageOutcome } from './usageApi'

/** An add that nobody finishes is undone after this long, putting the previous login back. */
export const ADD_TIMEOUT_MS = 15 * 60_000
/** For this long after a switch, a Claude session that writes the old account back into the config is corrected. */
export const GUARD_MS = 2 * 60_000
const LIMITS_SAVE_MS = 30_000
/** How old an account's fetched limits may be before the next fetch asks again. */
export const LIMITS_FETCH_MS = 5 * 60_000
/** A fetch someone asked for (opening the switcher) is still throttled to this. */
export const LIMITS_FETCH_MIN_MS = 60_000

/** Talks to Anthropic for limits. Injected so tests never reach the network. */
export interface UsageClient {
  fetchUsage(accessToken: string): Promise<UsageOutcome>
  refresh(credentials: string): Promise<RefreshOutcome>
}

export interface AccountsServiceDeps {
  vault: AccountVault
  credentials: CredentialStore
  paths: ClaudeLoginPaths
  /** Why switching cannot work here (platform), or null. */
  unsupported: string | null
  now?: () => number
  onChange?: (report: AccountsReport) => void
  /** Told when an add finished by itself (the person signed in in the Claude tab). */
  onAdded?: (account: ClaudeAccount) => void
  usage?: UsageClient
}

interface Live {
  credentials: string | null
  oauth: OauthAccount | null
  id: string | null
}

const publicAccount = ({ organizationId: _org, ...account }: StoredAccount): ClaudeAccount => account

/**
 * Owns the switch. Claude Code's login is two things: the credential (file or Keychain) and the `oauthAccount` block of
 * its config. A switch saves the live pair into the account it belongs to (tokens rotate, so the live copy is the newest),
 * then writes the target's pair, checks it, and puts the old pair back if anything failed.
 */
export class AccountsService {
  private queue: Promise<unknown> = Promise.resolve()
  private activeId: string | null = null
  private activeSince: number
  private guard: { id: string; credentials: string; until: number } | null = null
  private liveLimits: AgentLimitEntry | null = null
  private limitsSavedAt = 0
  private readonly fetchedAt = new Map<string, number>()
  private fetching: Promise<void> | null = null
  /** Counts requests sent to Anthropic (usage or token), so a fetch knows whether it reached the network. */
  private networkCalls = 0
  private readonly now: () => number

  constructor(private readonly deps: AccountsServiceDeps) {
    this.now = deps.now ?? Date.now
    this.activeSince = this.now()
  }

  async init(): Promise<void> {
    await this.deps.vault.load()
    this.activeId = (await this.readLive()).id
  }

  /** One change at a time: a switch never overlaps an add, a remove or another switch. */
  private exclusive<T>(run: () => Promise<T>): Promise<T> {
    const next = this.queue.then(run, run)
    this.queue = next.catch(() => undefined)
    return next
  }

  private available(): string | null {
    if (this.deps.unsupported) return this.deps.unsupported
    if (!this.deps.vault.available()) return 'This computer cannot encrypt saved logins (no system keyring), so Dawsha will not store them.'
    return null
  }

  private async readLive(): Promise<Live> {
    const [credentials, oauth] = await Promise.all([this.deps.credentials.read(), readOauthAccount(this.deps.paths.configJson)])
    const identity = identityOf(oauth)
    const id = identity ? accountId(identity.email, identity.organizationId) : null
    return { credentials, oauth, id: id && this.deps.vault.find(id) ? id : null }
  }

  async report(): Promise<AccountsReport> {
    await this.deps.vault.load()
    const reason = this.available()
    const oauth = await readOauthAccount(this.deps.paths.configJson)
    const identity = identityOf(oauth)
    const id = identity ? accountId(identity.email, identity.organizationId) : null
    const activeId = id && this.deps.vault.find(id) ? id : null
    this.noteActive(activeId)
    const pending = this.deps.vault.pendingAdd()
    return {
      available: reason === null,
      reason,
      accounts: this.deps.vault.accounts().map((account) => publicAccount(account.id === activeId && this.liveLimits ? { ...account, limits: this.liveLimits } : account)),
      activeId,
      live: identity ? { email: identity.email, organizationName: identity.organizationName, plan: identity.plan } : null,
      activeSince: this.activeSince,
      pendingAdd: pending ? { startedAt: pending.startedAt, replaceId: pending.replaceId } : null
    }
  }

  /** A different account became active (a switch, or a login outside Dawsha): limits seen before now are not its own. */
  private noteActive(id: string | null): void {
    if (id === this.activeId) return
    this.activeId = id
    this.activeSince = this.now()
    this.liveLimits = null
  }

  private async changed(message?: string): Promise<AccountsResult> {
    const report = await this.report()
    this.deps.onChange?.(report)
    return { ok: true, report, ...(message ? { message } : {}) }
  }

  private async fail(error: string): Promise<AccountsResult> {
    return { ok: false, error, report: await this.report().catch(() => undefined) }
  }

  /** Stores the live login under the account it belongs to. Returns the stored account, or an error sentence. */
  private async capture(live: Live): Promise<StoredAccount | string> {
    const identity = identityOf(live.oauth)
    if (!identity || !live.credentials || !live.oauth) return 'Claude Code is not signed in. Sign in first, then save the account.'
    const id = accountId(identity.email, identity.organizationId)
    const vault = this.deps.vault
    const known = vault.find(id)
    if (!known && vault.accounts().length >= MAX_ACCOUNTS) return `Dawsha keeps up to ${MAX_ACCOUNTS} accounts. Remove one first.`
    const account: StoredAccount = {
      id,
      email: identity.email,
      organizationName: identity.organizationName,
      organizationId: identity.organizationId,
      plan: identity.plan,
      label: known?.label ?? '',
      color: known?.color ?? vault.nextColor(),
      enabled: known?.enabled ?? true,
      addedAt: known?.addedAt ?? this.now(),
      lastUsedAt: this.now(),
      limits: known?.limits ?? null,
      // A login just captured from Claude Code works: it is the one Claude is using.
      needsLogin: false
    }
    await vault.put(account, { credentials: live.credentials, oauthAccount: live.oauth })
    return account
  }

  saveCurrent(): Promise<AccountsResult> {
    return this.exclusive(async () => {
      const reason = this.available()
      if (reason) return this.fail(reason)
      const known = new Set(this.deps.vault.accounts().map((account) => account.id))
      const saved = await this.capture(await this.readLive())
      if (typeof saved === 'string') return this.fail(saved)
      return this.changed(known.has(saved.id) ? `Updated the saved login for ${accountName(saved)}.` : `Saved ${accountName(saved)}.`)
    })
  }

  switchTo(id: string): Promise<AccountsResult> {
    return this.exclusive(async () => {
      const reason = this.available()
      if (reason) return this.fail(reason)
      const vault = this.deps.vault
      const target = vault.find(id)
      if (!target) return this.fail('That account is no longer saved.')
      if (vault.pendingAdd()) return this.fail('Finish or cancel adding an account first.')
      const live = await this.readLive()
      if (live.id === id) return this.changed(`${accountName(target)} is already active.`)
      const login = await vault.readLogin(id)
      if (!login) return this.fail(`The saved login for ${accountName(target)} could not be read. Use Update login to sign in again.`)
      // The live login is newer than any saved copy of it (Claude refreshes tokens as it runs), so keep it first.
      if (live.id) {
        const kept = await this.capture(live)
        if (typeof kept === 'string') return this.fail(kept)
      }
      const done = await this.apply(login, live)
      if (done !== null) return this.fail(done)
      await vault.patch(id, { lastUsedAt: this.now() })
      this.noteActive(id)
      this.guard = { id, credentials: login.credentials, until: this.now() + GUARD_MS }
      return this.changed(`Switched to ${accountName(target)}${target.plan ? ` (${target.plan})` : ''}.`)
    })
  }

  /** Writes a login into place and checks it. On failure the previous login is put back; returns the error sentence or null. */
  private async apply(login: SavedLogin, previous: Live): Promise<string | null> {
    const wanted = identityOf(login.oauthAccount)
    try {
      await this.deps.credentials.write(login.credentials)
      await writeOauthAccount(this.deps.paths.configJson, login.oauthAccount)
      const [credentials, oauth] = await Promise.all([this.deps.credentials.read(), readOauthAccount(this.deps.paths.configJson)])
      const got = identityOf(oauth)
      if (credentials !== login.credentials || !got || !wanted || got.email !== wanted.email) throw new Error('The new login did not read back.')
      return null
    } catch (error) {
      await this.restore(previous)
      const detail = error instanceof Error && error.message ? ` ${error.message}` : ''
      return `The switch did not complete, so your previous login was put back.${detail}`
    }
  }

  private async restore(previous: Live): Promise<void> {
    try {
      if (previous.credentials) await this.deps.credentials.write(previous.credentials)
      else await this.deps.credentials.clear()
      await writeOauthAccount(this.deps.paths.configJson, previous.oauth)
    } catch (error) {
      console.warn('Could not put the previous Claude login back', error)
    }
  }

  update(id: string, patch: AccountPatch): Promise<AccountsResult> {
    return this.exclusive(async () => {
      if (!this.deps.vault.find(id)) return this.fail('That account is no longer saved.')
      await this.deps.vault.patch(id, patch)
      return this.changed()
    })
  }

  reorder(ids: string[]): Promise<AccountsResult> {
    return this.exclusive(async () => {
      await this.deps.vault.reorder(ids)
      return this.changed()
    })
  }

  /** Forgets the saved copy. Claude Code stays signed in as it is: removing never signs anyone out. */
  remove(id: string): Promise<AccountsResult> {
    return this.exclusive(async () => {
      const account = this.deps.vault.find(id)
      if (!account) return this.fail('That account is no longer saved.')
      await this.deps.vault.remove(id)
      if (this.guard?.id === id) this.guard = null
      return this.changed(`Removed ${accountName(account)} from Dawsha.`)
    })
  }

  /**
   * Starts adding an account: keeps the live login, then signs Claude Code out locally (the credential and `oauthAccount`
   * are moved aside, nothing is revoked) so the next Claude session asks for a login. `poll` saves it when it appears.
   */
  beginAdd(replaceId: string | null = null): Promise<AccountsResult> {
    return this.exclusive(async () => {
      const reason = this.available()
      if (reason) return this.fail(reason)
      const vault = this.deps.vault
      if (vault.pendingAdd()) return this.fail('An account is already being added. Finish or cancel it first.')
      if (replaceId && !vault.find(replaceId)) return this.fail('That account is no longer saved.')
      if (!replaceId && vault.accounts().length >= MAX_ACCOUNTS) return this.fail(`Dawsha keeps up to ${MAX_ACCOUNTS} accounts. Remove one first.`)
      const live = await this.readLive()
      let previousId: string | null = null
      if (live.credentials && identityOf(live.oauth)) {
        const kept = await this.capture(live)
        if (typeof kept === 'string') return this.fail(kept)
        previousId = kept.id
      }
      await vault.setPendingAdd({ startedAt: this.now(), replaceId, previousId })
      try {
        await this.deps.credentials.clear()
        await writeOauthAccount(this.deps.paths.configJson, null)
      } catch {
        await this.restore(live)
        await vault.setPendingAdd(null)
        return this.fail('Claude’s login could not be moved aside, so nothing was changed.')
      }
      this.guard = null
      this.noteActive(null)
      return this.changed()
    })
  }

  /** Stops adding. A login that arrived meanwhile is kept; otherwise the previous login goes back. */
  cancelAdd(): Promise<AccountsResult> {
    return this.exclusive(() => this.finishAdd(true))
  }

  private async finishAdd(cancel: boolean): Promise<AccountsResult> {
    const vault = this.deps.vault
    const pending = vault.pendingAdd()
    if (!pending) return this.changed()
    const live = await this.readLive()
    const identity = identityOf(live.oauth)
    if (live.credentials && identity) {
      const before = new Set(vault.accounts().map((account) => account.id))
      const saved = await this.capture(live)
      await vault.setPendingAdd(null)
      if (typeof saved === 'string') return this.fail(saved)
      this.noteActive(saved.id)
      const replaced = pending.replaceId && pending.replaceId !== saved.id ? vault.find(pending.replaceId) : null
      const message = replaced
        ? `You signed in as ${saved.email}, not ${replaced.email}. It was saved as its own account.`
        : before.has(saved.id) ? `Updated the login for ${accountName(saved)}.` : `Saved ${accountName(saved)}.`
      this.deps.onAdded?.(publicAccount(saved))
      return this.changed(message)
    }
    if (!cancel) return this.changed()
    const previous = pending.previousId ? await vault.readLogin(pending.previousId) : null
    await vault.setPendingAdd(null)
    if (previous) {
      const failed = await this.apply(previous, live)
      if (failed) return this.fail(failed)
      this.noteActive(pending.previousId)
      return this.changed('Adding was cancelled. Your previous login is back.')
    }
    return this.changed('Adding was cancelled.')
  }

  /**
   * Called on a timer. Finishes an add once the person has signed in (or undoes it after ADD_TIMEOUT_MS), and for a short
   * while after a switch corrects a Claude session that writes the old account's `oauthAccount` back over the new one.
   */
  poll(): Promise<void> {
    return this.exclusive(async () => {
      await this.deps.vault.load()
      const pending = this.deps.vault.pendingAdd()
      if (pending) {
        const expired = this.now() - pending.startedAt > ADD_TIMEOUT_MS
        const live = await this.readLive()
        if (expired || (live.credentials && identityOf(live.oauth))) {
          const result = await this.finishAdd(expired)
          if (!result.ok) console.warn('Could not finish adding a Claude account:', result.error)
        }
        return
      }
      const guard = this.guard
      if (guard && this.now() > guard.until) this.guard = null
      if (this.guard) {
        const live = await this.readLive()
        if (live.credentials !== this.guard.credentials) this.guard = null
        else if (live.id !== this.guard.id) {
          const login = await this.deps.vault.readLogin(this.guard.id)
          if (login) await writeOauthAccount(this.deps.paths.configJson, login.oauthAccount).catch(() => undefined)
        }
      }
      const before = this.activeId
      const report = await this.report()
      if (report.activeId !== before) this.deps.onChange?.(report)
    })
  }

  /** Limits Claude reported. Only readings taken after the active account became active are its own. */
  recordStatus(infos: readonly StatusInfo[]): void {
    const id = this.activeId
    if (!id) return
    const latest = infos.filter((info) => info.rateLimits.length > 0 && info.receivedAt >= this.activeSince).sort((a, b) => b.receivedAt - a.receivedAt)[0]
    if (!latest || (this.liveLimits && this.liveLimits.at >= latest.receivedAt)) return
    this.liveLimits = { windows: latest.rateLimits.map((w) => ({ key: w.key, label: w.label, percent: w.percent, resetsAt: w.resetsAt })), at: latest.receivedAt }
    if (this.now() - this.limitsSavedAt < LIMITS_SAVE_MS) return
    this.limitsSavedAt = this.now()
    void this.exclusive(() => this.deps.vault.patch(id, { limits: this.liveLimits })).catch(() => undefined)
  }

  /**
   * Asks Anthropic for each saved account's limits. The rule that keeps logins safe: the ACTIVE account's token belongs
   * to Claude Code, so it is only read, never refreshed (refreshing would rotate it and sign Claude out); when it has
   * expired that account waits for Claude to refresh it. A saved, inactive login is Dawsha's alone: an expired one is
   * refreshed and the rotated login stored at once, inside the same queue as switches, so a switch never applies a
   * stale copy. A refused refresh marks the account as needing Update login.
   */
  refreshLimits(force = false): Promise<void> {
    if (!this.deps.usage || this.available() !== null) return Promise.resolve()
    this.fetching ??= this.fetchAll(force).finally(() => { this.fetching = null })
    return this.fetching
  }

  private async fetchAll(force: boolean): Promise<void> {
    await this.deps.vault.load()
    if (this.deps.vault.pendingAdd()) return
    let changed = false
    for (const account of this.deps.vault.accounts()) {
      // A refused login stays refused: no request is sent for it until Update login saves a new one.
      if (account.needsLogin) continue
      const last = this.fetchedAt.get(account.id) ?? 0
      if (this.now() - last < (force ? LIMITS_FETCH_MIN_MS : LIMITS_FETCH_MS)) continue
      const before = JSON.stringify([account.limits, account.needsLogin])
      const calls = this.networkCalls
      const startedAt = this.now()
      await this.fetchOne(account.id)
      // The wait starts only once a request went out. A local read that failed (the credential was being rewritten,
      // or the active token has expired and Claude has not renewed it yet) is tried again next time.
      if (this.networkCalls !== calls) this.fetchedAt.set(account.id, startedAt)
      const after = this.deps.vault.find(account.id)
      if (after && JSON.stringify([after.limits, after.needsLogin]) !== before) changed = true
    }
    if (changed) this.deps.onChange?.(await this.report())
  }

  /** Fetches one account's limits and stores them on the account. */
  private async fetchOne(id: string): Promise<void> {
    const usage = this.deps.usage as UsageClient
    const active = id === this.activeId
    let token: string | null
    if (active) {
      const fields = oauthFields(await this.deps.credentials.read())
      token = fields.accessToken && !accessExpired(fields, this.now()) ? fields.accessToken : null
    } else {
      token = await this.exclusive(() => this.freshSavedToken(id))
    }
    if (!token) return
    this.networkCalls++
    let outcome = await usage.fetchUsage(token)
    if (!outcome.ok && outcome.reason === 'unauthorized' && !active) {
      // The saved access token was refused before its expiry: one refresh, then one more try.
      const retry = await this.exclusive(() => this.freshSavedToken(id, true))
      if (retry) {
        this.networkCalls++
        outcome = await usage.fetchUsage(retry)
      }
    }
    if (!outcome.ok) return
    const limits = outcome.limits
    await this.exclusive(async () => {
      if (!this.deps.vault.find(id)) return
      await this.deps.vault.patch(id, { limits, needsLogin: false })
      if (id === this.activeId && (!this.liveLimits || this.liveLimits.at <= limits.at)) this.liveLimits = limits
    })
  }

  /** A usable access token from a saved (inactive) login, refreshing and storing it first when it has expired. */
  private async freshSavedToken(id: string, forceRefresh = false): Promise<string | null> {
    if (id === this.activeId) return null
    const account = this.deps.vault.find(id)
    const login = account ? await this.deps.vault.readLogin(id) : null
    if (!account || !login) return null
    const fields = oauthFields(login.credentials)
    if (fields.accessToken && !forceRefresh && !accessExpired(fields, this.now())) return fields.accessToken
    this.networkCalls++
    const refreshed = await (this.deps.usage as UsageClient).refresh(login.credentials)
    if (!refreshed.ok) {
      if (refreshed.reason === 'dead' && !account.needsLogin) await this.deps.vault.patch(id, { needsLogin: true })
      return null
    }
    // Store the rotated login before anything else: the old refresh token no longer works.
    await this.deps.vault.put({ ...account, needsLogin: false }, { credentials: refreshed.credentials, oauthAccount: login.oauthAccount })
    return oauthFields(refreshed.credentials).accessToken
  }

  /** The active account's newest reading of its own, for the top bar and the near-limit check. */
  currentLimits(): AgentLimitEntry | null {
    return this.liveLimits ?? (this.activeId ? this.deps.vault.find(this.activeId)?.limits ?? null : null)
  }

  /** True while something needs quick polling: an add in progress, or the guard after a switch. */
  busy(): boolean {
    return this.deps.vault.pendingAdd() !== null || (this.guard !== null && this.now() <= this.guard.until)
  }

  currentActiveId(): string | null {
    return this.activeId
  }

  async flush(): Promise<void> {
    const id = this.activeId
    if (id && this.liveLimits) await this.exclusive(() => this.deps.vault.patch(id, { limits: this.liveLimits })).catch(() => undefined)
  }
}
