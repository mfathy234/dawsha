import { execFile } from 'node:child_process'
import { mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { homedir, userInfo } from 'node:os'
import { dirname, join } from 'node:path'
import { claudePlan } from '../../shared/agentAccounts'
import type { LiveIdentity } from '../../shared/accounts'
import { readSnapshot, saveAtomically } from '../mcpFiles'

/** Where Claude Code keeps the login it is using now. */
export interface ClaudeLoginPaths {
  /** The global config holding `oauthAccount` (who is signed in). */
  configJson: string
  /** The credential file (Windows and Linux; macOS falls back to it when the Keychain is unavailable). */
  credentials: string
}

/**
 * Mirrors Claude Code: `CLAUDE_CONFIG_DIR` holds both files; otherwise the config sits in the home folder and the
 * credentials in `~/.claude`. `DAWSHA_CLAUDE_HOME` (tests, portable setups) holds both, like a config dir.
 */
export function claudeLoginPaths(env: NodeJS.ProcessEnv = process.env, home: string = env.USERPROFILE ?? homedir()): ClaudeLoginPaths {
  const dir = env.DAWSHA_CLAUDE_HOME ?? env.CLAUDE_CONFIG_DIR
  if (dir) return { configJson: join(dir, '.claude.json'), credentials: join(dir, '.credentials.json') }
  return { configJson: join(home, '.claude.json'), credentials: join(home, '.claude', '.credentials.json') }
}

/** Reads and writes the credential Claude Code uses. The text is opaque to Dawsha: it is only stored and put back. */
export interface CredentialStore {
  read(): Promise<string | null>
  write(text: string): Promise<void>
  clear(): Promise<void>
}

export function fileCredentialStore(path: string): CredentialStore {
  return {
    async read() {
      try {
        const text = await readFile(path, 'utf8')
        return text.trim() ? text : null
      } catch {
        return null
      }
    },
    async write(text) {
      await mkdir(dirname(path), { recursive: true })
      const temp = `${path}.dawsha-tmp`
      try {
        await writeFile(temp, text, { encoding: 'utf8', mode: 0o600 })
        await renameWithRetry(temp, path)
      } catch (error) {
        await rm(temp, { force: true }).catch(() => undefined)
        throw error
      }
    },
    async clear() {
      await rm(path, { force: true })
    }
  }
}

/** Windows can briefly lock a file another process is reading; a rename over it then fails with EPERM/EBUSY. */
async function renameWithRetry(from: string, to: string): Promise<void> {
  for (let attempt = 0; ; attempt++) {
    try {
      await rename(from, to)
      return
    } catch (error) {
      const code = (error as NodeJS.ErrnoException).code
      if (attempt >= 5 || (code !== 'EPERM' && code !== 'EBUSY' && code !== 'EACCES')) throw error
      await new Promise((resolve) => setTimeout(resolve, 40 * (attempt + 1)))
    }
  }
}

export type SecurityRunner = (args: string[], input?: string) => Promise<{ code: number; stdout: string }>

const SECURITY = '/usr/bin/security'
const KEYCHAIN_SERVICE = 'Claude Code-credentials'

export const runSecurity: SecurityRunner = (args, input) =>
  new Promise((resolve) => {
    const child = execFile(SECURITY, args, { maxBuffer: 4 * 1024 * 1024, timeout: 15_000 }, (error, stdout) => {
      const code = error ? (typeof (error as { code?: unknown }).code === 'number' ? ((error as { code: number }).code) : 1) : 0
      resolve({ code, stdout: String(stdout) })
    })
    if (input !== undefined) child.stdin?.end(input)
  })

const quote = (value: string): string => `"${value.replace(/["\\]/g, '\\$&')}"`

/**
 * The macOS Keychain item Claude Code keeps its login in. Secrets go in hex on stdin (`security -i`), never in argv,
 * so they never show in a process list.
 */
export function keychainCredentialStore(run: SecurityRunner = runSecurity, account: string = process.env.USER || userInfo().username): CredentialStore {
  return {
    async read() {
      const result = await run(['find-generic-password', '-s', KEYCHAIN_SERVICE, '-a', account, '-w'])
      if (result.code !== 0) return null
      const text = result.stdout.replace(/\r?\n$/, '')
      return text.trim() ? text : null
    },
    async write(text) {
      const hex = Buffer.from(text, 'utf8').toString('hex')
      const result = await run(['-i'], `add-generic-password -U -s ${quote(KEYCHAIN_SERVICE)} -a ${quote(account)} -X ${hex}\n`)
      if (result.code !== 0) throw new Error('The Keychain refused the login.')
    },
    async clear() {
      await run(['delete-generic-password', '-s', KEYCHAIN_SERVICE, '-a', account])
    }
  }
}

/** The platform's store: the Keychain on macOS, the credential file elsewhere. */
export function platformCredentialStore(paths: ClaudeLoginPaths, platform: NodeJS.Platform = process.platform): CredentialStore {
  if (platform !== 'darwin') return fileCredentialStore(paths.credentials)
  const keychain = keychainCredentialStore()
  const file = fileCredentialStore(paths.credentials)
  return {
    // Claude Code falls back to the file when the Keychain cannot be used, so read that too.
    read: async () => (await keychain.read()) ?? (await file.read()),
    write: async (text) => {
      await keychain.write(text)
      if (await file.read()) await file.write(text)
    },
    clear: async () => {
      await keychain.clear()
      await file.clear()
    }
  }
}

/** Why the switcher cannot run on this setup, or null when it can. */
export function unsupportedReason(env: NodeJS.ProcessEnv = process.env, platform: NodeJS.Platform = process.platform): string | null {
  if (platform === 'darwin' && env.CLAUDE_CONFIG_DIR && !env.DAWSHA_CLAUDE_HOME) return 'Switching accounts is not supported on macOS while CLAUDE_CONFIG_DIR is set.'
  return null
}

const asRecord = (value: unknown): Record<string, unknown> | null =>
  typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : null

export type OauthAccount = Record<string, unknown>

export async function readOauthAccount(configJson: string): Promise<OauthAccount | null> {
  const snapshot = await readSnapshot(configJson)
  if (!snapshot) return null
  try {
    return asRecord(asRecord(JSON.parse(snapshot.text))?.oauthAccount)
  } catch {
    return null
  }
}

/** Who an `oauthAccount` block says is signed in. */
export function identityOf(oauth: OauthAccount | null): (LiveIdentity & { organizationId: string | null }) | null {
  const email = typeof oauth?.emailAddress === 'string' ? oauth.emailAddress.trim() : ''
  if (!oauth || !email) return null
  const org = typeof oauth.organizationName === 'string' && oauth.organizationName.trim() ? oauth.organizationName.trim() : null
  const orgId = typeof oauth.organizationUuid === 'string' && oauth.organizationUuid.trim() ? oauth.organizationUuid.trim() : null
  return { email, organizationName: org, organizationId: orgId, plan: claudePlan(oauth) }
}

/**
 * Replaces only the `oauthAccount` key of Claude's config (or removes it when `oauth` is null). Every other key stays as
 * it is. Claude Code writes this file often, so a save that loses the race is read and tried again.
 */
export async function writeOauthAccount(configJson: string, oauth: OauthAccount | null): Promise<void> {
  for (let attempt = 0; attempt < 6; attempt++) {
    const snapshot = await readSnapshot(configJson)
    if (!snapshot) {
      if (oauth === null) return
      await mkdir(dirname(configJson), { recursive: true })
      await writeFile(configJson, JSON.stringify({ oauthAccount: oauth }, null, 2), 'utf8')
      return
    }
    let config: Record<string, unknown>
    try {
      config = asRecord(JSON.parse(snapshot.text)) ?? {}
    } catch {
      throw new Error('Claude\u2019s config file could not be read, so it was left alone.')
    }
    const next = { ...config }
    if (oauth === null) delete next.oauthAccount
    else next.oauthAccount = oauth
    const done = await saveAtomically(configJson, JSON.stringify(next, null, 2), snapshot)
    if (done.ok) return
    await new Promise((resolve) => setTimeout(resolve, 60 * (attempt + 1)))
  }
  throw new Error('Claude kept changing its config file, so the switch was not finished.')
}
