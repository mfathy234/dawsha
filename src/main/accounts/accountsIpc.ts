import { ipcMain, net, safeStorage, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { join } from 'node:path'
import { ACCOUNTS_IPC, cleanLabel, isAccountColor, type AccountPatch, type AccountSettings, type AccountSuggestion, type AccountsReport, type AccountsResult } from '../../shared/accounts'
import type { AgentLimitEntry } from '../../shared/agentLimits'
import { decideRotation } from '../../shared/accountRotation'
import type { StatusInfo } from '../../shared/types'
import { claudeLoginPaths, platformCredentialStore, unsupportedReason } from './liveLogin'
import { AccountsService } from './service'
import { AccountVault, type Cipher } from './vault'
import { fetchUsage, refreshCredentials, type FetchLike } from './usageApi'

const BAD = 'That request was not valid.'
const POLL_ACTIVE_MS = 2000
const POLL_IDLE_MS = 15_000
const ROTATION_MS = 10_000
const LIMITS_TICK_MS = 60_000

/** Electron's net.fetch follows the system proxy, like the rest of Dawsha's network calls. */
const netFetch: FetchLike = (url, init) => net.fetch(url, init)

const isId = (value: unknown): value is string => typeof value === 'string' && /^[0-9a-f]{16}$/.test(value)

function fromAppWindow(window: BrowserWindow | null, event: IpcMainInvokeEvent): boolean {
  return !!window && !window.isDestroyed() && event.sender === window.webContents && event.senderFrame === window.webContents.mainFrame
}

const electronCipher: Cipher = {
  available: () => safeStorage.isEncryptionAvailable() && (process.platform !== 'linux' || safeStorage.getSelectedStorageBackend() !== 'basic_text'),
  encrypt: (text) => safeStorage.encryptString(text),
  decrypt: (data) => safeStorage.decryptString(data)
}

let service: AccountsService | null = null

/**
 * What the top bar should show as Claude's last known limits: the active saved account's own reading. Undefined when no
 * saved account is active, so the caller keeps its usual source.
 */
export function activeAccountLimits(): AgentLimitEntry | null | undefined {
  if (!service || service.currentActiveId() === null) return undefined
  return service.currentLimits()
}

export function recordAccountStatus(infos: readonly StatusInfo[]): void {
  service?.recordStatus(infos)
}

export interface AccountsIpcDeps {
  getWindow: () => BrowserWindow | null
  userData: string
  settings: () => AccountSettings
}

/** Account switching handlers. Requests name a saved account by id; logins never travel to the page. */
export function registerAccountsIpc({ getWindow, userData, settings }: AccountsIpcDeps): { stop: () => Promise<void> } {
  const push = (channel: string, payload: unknown): void => {
    const window = getWindow()
    if (window && !window.isDestroyed()) window.webContents.send(channel, payload)
  }
  const paths = claudeLoginPaths()
  const accounts = new AccountsService({
    vault: new AccountVault(join(userData, 'accounts'), electronCipher),
    credentials: platformCredentialStore(paths),
    paths,
    unsupported: unsupportedReason(),
    onChange: (report: AccountsReport) => push(ACCOUNTS_IPC.changed, report),
    usage: {
      fetchUsage: (token) => fetchUsage(netFetch, token),
      refresh: (credentials) => refreshCredentials(netFetch, credentials)
    }
  })
  service = accounts
  const ready = accounts.init().catch((error) => console.warn('Could not read saved Claude accounts', error))

  const handle = (channel: string, run: (...args: unknown[]) => Promise<AccountsResult>): void => {
    ipcMain.handle(channel, async (event, ...args: unknown[]) => {
      if (!fromAppWindow(getWindow(), event)) return { ok: false, error: BAD }
      await ready
      try {
        return await run(...args)
      } catch (error) {
        console.warn(`Account action ${channel} failed`, error)
        return { ok: false, error: 'Something went wrong. Nothing was changed.' }
      }
    })
  }

  ipcMain.handle(ACCOUNTS_IPC.list, async (event) => {
    await ready
    return fromAppWindow(getWindow(), event) ? accounts.report() : null
  })
  handle(ACCOUNTS_IPC.saveCurrent, () => accounts.saveCurrent())
  handle(ACCOUNTS_IPC.switchTo, async (id) => (isId(id) ? watched(accounts.switchTo(id)) : { ok: false, error: BAD }))
  handle(ACCOUNTS_IPC.update, async (id, raw) => {
    if (!isId(id) || !raw || typeof raw !== 'object') return { ok: false, error: BAD }
    const input = raw as Record<string, unknown>
    const patch: AccountPatch = {}
    if ('label' in input) {
      const label = cleanLabel(input.label)
      if (label === null) return { ok: false, error: BAD }
      patch.label = label
    }
    if ('color' in input) {
      if (!isAccountColor(input.color)) return { ok: false, error: BAD }
      patch.color = input.color
    }
    if ('enabled' in input) {
      if (typeof input.enabled !== 'boolean') return { ok: false, error: BAD }
      patch.enabled = input.enabled
    }
    return accounts.update(id, patch)
  })
  handle(ACCOUNTS_IPC.reorder, async (ids) => (Array.isArray(ids) && ids.length <= 100 && ids.every(isId) ? accounts.reorder(ids) : { ok: false, error: BAD }))
  handle(ACCOUNTS_IPC.remove, async (id) => (isId(id) ? accounts.remove(id) : { ok: false, error: BAD }))
  handle(ACCOUNTS_IPC.beginAdd, async (replaceId) => (replaceId == null || isId(replaceId) ? watched(accounts.beginAdd(replaceId ?? null)) : { ok: false, error: BAD }))
  handle(ACCOUNTS_IPC.cancelAdd, () => accounts.cancelAdd())
  // Opening the switcher or the Accounts page asks for fresh limits (main throttles to one fetch a minute per account).
  ipcMain.handle(ACCOUNTS_IPC.refreshLimits, async (event) => {
    if (!fromAppWindow(getWindow(), event)) return null
    await ready
    if (settings().fetchLimits) await accounts.refreshLimits(true).catch((error) => console.warn('Could not fetch account limits', error))
    return accounts.report()
  })
  const limitsTimer = setInterval(() => {
    if (settings().fetchLimits) void accounts.refreshLimits().catch((error) => console.warn('Could not fetch account limits', error))
  }, LIMITS_TICK_MS)
  limitsTimer.unref?.()
  void ready.then(() => { if (settings().fetchLimits) void accounts.refreshLimits().catch(() => undefined) })

  // Polls fast while an add or a just-made switch needs watching, slowly otherwise (to notice a login made outside Dawsha).
  let stopped = false
  let wake: (() => void) | null = null
  const loop = async (): Promise<void> => {
    await ready
    while (!stopped) {
      const delay = accounts.busy() ? POLL_ACTIVE_MS : POLL_IDLE_MS
      await new Promise<void>((resolve) => {
        const timer = setTimeout(resolve, delay)
        timer.unref?.()
        wake = () => {
          clearTimeout(timer)
          setTimeout(resolve, 300).unref?.()
        }
      })
      wake = null
      if (stopped) break
      await accounts.poll().catch((error) => console.warn('Account poll failed', error))
    }
  }
  void loop()
  // An add or a switch starts something to watch: poll soon instead of waiting for the slow timer.
  const watched = async (result: Promise<AccountsResult>): Promise<AccountsResult> => {
    const done = await result
    if (done.ok) wake?.()
    return done
  }

  // Near-limit check: one suggestion per account, window and reset, so a toast is not repeated every tick.
  const told = new Set<string>()
  const rotation = setInterval(() => {
    void (async () => {
      const current = settings()
      if (current.nearLimit === 'off') return
      const report = await accounts.report()
      if (!report.available || report.pendingAdd) return
      const decision = decideRotation({ accounts: report.accounts, activeId: report.activeId, current: accounts.currentLimits(), settings: current, now: Date.now() })
      if (decision.action === 'none') return
      const key = `${decision.fromId}:${decision.windowKey}:${decision.resetsAt ?? ''}`
      if (told.has(key)) return
      told.add(key)
      // Automatic mode switches by itself only when it may also decide about open tabs; "Ask" turns it into a suggestion.
      if (decision.action === 'switch' && current.openTabs !== 'ask') {
        const result = await accounts.switchTo(decision.toId)
        if (result.ok) {
          const suggestion: AccountSuggestion = { fromId: decision.fromId, toId: decision.toId, message: `${decision.message} Dawsha switched to it.`, switched: true }
          push(ACCOUNTS_IPC.suggestion, suggestion)
          return
        }
      }
      push(ACCOUNTS_IPC.suggestion, { fromId: decision.fromId, toId: decision.toId, message: decision.message, switched: false } satisfies AccountSuggestion)
    })().catch((error) => console.warn('Near-limit account check failed', error))
  }, ROTATION_MS)
  rotation.unref?.()

  return {
    stop: async () => {
      stopped = true
      wake?.()
      clearInterval(limitsTimer)
      clearInterval(rotation)
      await accounts.flush()
    }
  }
}
