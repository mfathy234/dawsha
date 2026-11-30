import { createHash } from 'node:crypto'
import { mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { ACCOUNT_COLORS, cleanLabel, isAccountColor, type AccountColor, type ClaudeAccount, type PendingAdd } from '../../shared/accounts'
import type { AgentLimitEntry } from '../../shared/agentLimits'
import type { OauthAccount } from './liveLogin'

/** Encrypts saved logins with the operating system's keystore (Electron safeStorage in the app, a fake in tests). */
export interface Cipher {
  available(): boolean
  encrypt(text: string): Buffer
  decrypt(data: Buffer): string
}

/** One saved login: the credential text Claude Code keeps, and who it belongs to. */
export interface SavedLogin {
  credentials: string
  oauthAccount: OauthAccount
}

export type StoredAccount = Omit<ClaudeAccount, 'limits'> & { organizationId: string | null; limits: AgentLimitEntry | null }

interface IndexFile {
  version: 1
  accounts: StoredAccount[]
  pendingAdd: (PendingAdd & { previousId: string | null }) | null
}

const EMPTY: IndexFile = { version: 1, accounts: [], pendingAdd: null }

export const accountId = (email: string, organizationId: string | null): string =>
  createHash('sha256').update(`${email.toLowerCase()}\n${organizationId ?? ''}`).digest('hex').slice(0, 16)

const isId = (value: unknown): value is string => typeof value === 'string' && /^[0-9a-f]{16}$/.test(value)
const num = (value: unknown): number | null => (typeof value === 'number' && Number.isFinite(value) ? value : null)
const str = (value: unknown): string | null => (typeof value === 'string' && value.trim() ? value.trim() : null)

function sanitizeLimits(value: unknown): AgentLimitEntry | null {
  if (!value || typeof value !== 'object') return null
  const raw = value as Record<string, unknown>
  const at = num(raw.at)
  if (at === null || !Array.isArray(raw.windows)) return null
  const windows = raw.windows.flatMap((item) => {
    if (!item || typeof item !== 'object') return []
    const w = item as Record<string, unknown>
    const key = str(w.key)
    const percent = num(w.percent)
    if (!key || percent === null) return []
    return [{ key, label: str(w.label) ?? key, percent, resetsAt: num(w.resetsAt) }]
  })
  return windows.length ? { at, windows } : null
}

function sanitizeAccount(value: unknown, index: number): StoredAccount | null {
  if (!value || typeof value !== 'object') return null
  const raw = value as Record<string, unknown>
  const email = str(raw.email)
  if (!isId(raw.id) || !email) return null
  return {
    id: raw.id,
    email,
    organizationName: str(raw.organizationName),
    organizationId: str(raw.organizationId),
    plan: str(raw.plan),
    label: cleanLabel(raw.label) ?? '',
    color: isAccountColor(raw.color) ? raw.color : ACCOUNT_COLORS[index % ACCOUNT_COLORS.length],
    enabled: raw.enabled !== false,
    addedAt: num(raw.addedAt) ?? Date.now(),
    lastUsedAt: num(raw.lastUsedAt),
    limits: sanitizeLimits(raw.limits),
    needsLogin: raw.needsLogin === true
  }
}

function sanitizeIndex(value: unknown): IndexFile {
  if (!value || typeof value !== 'object') return { ...EMPTY }
  const raw = value as Record<string, unknown>
  const seen = new Set<string>()
  const accounts = (Array.isArray(raw.accounts) ? raw.accounts : []).flatMap((item, index) => {
    const account = sanitizeAccount(item, index)
    if (!account || seen.has(account.id)) return []
    seen.add(account.id)
    return [account]
  })
  const p = raw.pendingAdd && typeof raw.pendingAdd === 'object' ? (raw.pendingAdd as Record<string, unknown>) : null
  const startedAt = num(p?.startedAt)
  const pendingAdd = p && startedAt !== null ? { startedAt, replaceId: isId(p.replaceId) ? p.replaceId : null, previousId: isId(p.previousId) ? p.previousId : null } : null
  return { version: 1, accounts, pendingAdd }
}

/** Saved accounts: a plain index (no secrets) plus one encrypted file per login, all in Dawsha's own folder. */
export class AccountVault {
  private index: IndexFile = { ...EMPTY }
  private loaded = false

  constructor(private readonly dir: string, private readonly cipher: Cipher) {}

  available(): boolean {
    try {
      return this.cipher.available()
    } catch {
      return false
    }
  }

  async load(): Promise<void> {
    if (this.loaded) return
    try {
      this.index = sanitizeIndex(JSON.parse(await readFile(join(this.dir, 'index.json'), 'utf8')))
    } catch {
      this.index = { ...EMPTY }
    }
    this.loaded = true
  }

  accounts(): StoredAccount[] {
    return this.index.accounts
  }

  find(id: string): StoredAccount | undefined {
    return this.index.accounts.find((account) => account.id === id)
  }

  pendingAdd(): IndexFile['pendingAdd'] {
    return this.index.pendingAdd
  }

  async setPendingAdd(pending: IndexFile['pendingAdd']): Promise<void> {
    this.index = { ...this.index, pendingAdd: pending }
    await this.saveIndex()
  }

  nextColor(): AccountColor {
    const used = new Set(this.index.accounts.map((account) => account.color))
    return ACCOUNT_COLORS.find((color) => !used.has(color)) ?? ACCOUNT_COLORS[this.index.accounts.length % ACCOUNT_COLORS.length]
  }

  /** Adds the account or refreshes its saved login. The login is written before the index, so the index never names a missing file. */
  async put(account: StoredAccount, login: SavedLogin): Promise<void> {
    await this.writeLogin(account.id, login)
    const exists = this.index.accounts.some((item) => item.id === account.id)
    const accounts = exists ? this.index.accounts.map((item) => (item.id === account.id ? account : item)) : [...this.index.accounts, account]
    this.index = { ...this.index, accounts }
    await this.saveIndex()
  }

  async patch(id: string, change: Partial<StoredAccount>): Promise<void> {
    this.index = { ...this.index, accounts: this.index.accounts.map((item) => (item.id === id ? { ...item, ...change, id } : item)) }
    await this.saveIndex()
  }

  async reorder(ids: readonly string[]): Promise<void> {
    const byId = new Map(this.index.accounts.map((account) => [account.id, account]))
    const ordered = ids.flatMap((id) => (byId.has(id) ? [byId.get(id) as StoredAccount] : []))
    const rest = this.index.accounts.filter((account) => !ids.includes(account.id))
    this.index = { ...this.index, accounts: [...ordered, ...rest] }
    await this.saveIndex()
  }

  async remove(id: string): Promise<void> {
    this.index = { ...this.index, accounts: this.index.accounts.filter((account) => account.id !== id) }
    await this.saveIndex()
    await rm(this.loginPath(id), { force: true })
  }

  async readLogin(id: string): Promise<SavedLogin | null> {
    try {
      const parsed = JSON.parse(this.cipher.decrypt(await readFile(this.loginPath(id)))) as Partial<SavedLogin>
      if (typeof parsed.credentials !== 'string' || !parsed.oauthAccount || typeof parsed.oauthAccount !== 'object') return null
      return { credentials: parsed.credentials, oauthAccount: parsed.oauthAccount }
    } catch {
      return null
    }
  }

  private loginPath(id: string): string {
    return join(this.dir, `${id}.bin`)
  }

  private async writeLogin(id: string, login: SavedLogin): Promise<void> {
    await this.atomicWrite(this.loginPath(id), this.cipher.encrypt(JSON.stringify(login)))
  }

  private async saveIndex(): Promise<void> {
    await this.atomicWrite(join(this.dir, 'index.json'), JSON.stringify(this.index, null, 2))
  }

  private async atomicWrite(path: string, data: string | Buffer): Promise<void> {
    await mkdir(this.dir, { recursive: true })
    const temp = `${path}.tmp`
    await writeFile(temp, data, { mode: 0o600 })
    await rename(temp, path)
  }
}
