import { api } from '../api'
import { store } from '../state'
import { openSettings, restartTab, saveSettings, startSession } from '../actions'
import { toast } from '../components/toast'
import { choiceDialog, confirmDialog } from '../components/dialogs'
import { accountName, type AccountSettings, type AccountSuggestion, type AccountsReport, type AccountsResult, type ClaudeAccount } from '../../shared/accounts'

/** The page's copy of the saved accounts, kept fresh by main's `accounts:changed` pushes. */
let report: AccountsReport | null = null
const listeners = new Set<(report: AccountsReport) => void>()
let loading: Promise<AccountsReport | null> | null = null
/** Emails Dawsha already offered to save, so the offer is made once per login. */
const offered = new Set<string>()

export const accountsReport = (): AccountsReport | null => report

export function onAccounts(listener: (report: AccountsReport) => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

function publish(next: AccountsReport): void {
  report = next
  for (const listener of listeners) listener(next)
  offerToSave(next)
}

export function loadAccounts(): Promise<AccountsReport | null> {
  loading ??= api.accounts.list().then((next) => {
    if (next) publish(next)
    return next
  }, () => null).finally(() => { loading = null })
  return loading
}

/** Asks main for fresh limits of every account (main throttles it); the report arrives through onAccounts. */
export function refreshAccountLimits(): void {
  if (!store.state.settings.accounts.fetchLimits) return
  void api.accounts.refreshLimits().then((next) => { if (next) publish(next) }, () => undefined)
}

export const findAccount = (id: string | null): ClaudeAccount | undefined => (id ? report?.accounts.find((account) => account.id === id) : undefined)

export const accountSettings = (): AccountSettings => store.state.settings.accounts

export function setAccountSettings(patch: Partial<AccountSettings>): void {
  const accounts = { ...store.state.settings.accounts, ...patch }
  // Update the page first, like the other settings toggles: saveSettings only writes the file.
  store.set((s) => ({ ...s, settings: { ...s.settings, accounts } }))
  void saveSettings({ accounts })
}

/** Claude tabs whose process is running: these are the ones a switch affects. */
export function runningClaudeTabs(): { paneId: string; termId: string }[] {
  return store.state.panes.flatMap((pane) => pane.tabs.filter((tab) => tab.agent === 'claude' && tab.status !== 'exited').map((tab) => ({ paneId: pane.id, termId: tab.id })))
}

function handle(result: AccountsResult, quiet = false): boolean {
  if (result.report) publish(result.report)
  if (!result.ok) {
    toast(result.error)
    return false
  }
  if (result.message && !quiet) toast(result.message, 'info')
  return true
}

type TabChoice = 'restart' | 'leave'

async function askAboutTabs(target: ClaudeAccount, count: number): Promise<TabChoice | null> {
  const policy = accountSettings().openTabs
  if (count === 0) return 'leave'
  if (policy !== 'ask') return policy
  const tabs = count === 1 ? '1 Claude tab is' : `${count} Claude tabs are`
  return choiceDialog<TabChoice>({
    title: `Switch to ${accountName(target)}?`,
    body: `${tabs} open. Resuming restarts them on the new account and picks each conversation up where it was. Left running, they move to the new account with their next message.`,
    choices: [
      { label: 'Switch only', value: 'leave', kind: 'ghost' },
      { label: 'Switch and resume tabs', value: 'restart', kind: 'primary' }
    ]
  })
}

async function restartClaudeTabs(tabs: { paneId: string; termId: string }[]): Promise<void> {
  for (const tab of tabs) await restartTab(tab.paneId, tab.termId)
}

/** Switches the active Claude login, handling open tabs as the setting says, with Undo in the toast. */
export async function switchAccount(id: string, choice?: TabChoice): Promise<boolean> {
  const target = findAccount(id) ?? (await loadAccounts())?.accounts.find((account) => account.id === id)
  if (!target) return false
  if (report?.activeId === id) {
    toast(`${accountName(target)} is already active.`, 'info')
    return true
  }
  const tabs = runningClaudeTabs()
  const picked = choice ?? (await askAboutTabs(target, tabs.length))
  if (!picked) return false
  const previousId = report?.activeId ?? null
  const result = await api.accounts.switchTo(id)
  if (!handle(result, true)) return false
  if (picked === 'restart') await restartClaudeTabs(tabs)
  const message = result.ok ? result.message ?? `Switched to ${accountName(target)}.` : ''
  const back = findAccount(previousId)
  toast(picked === 'restart' && tabs.length > 0 ? `${message} ${tabs.length === 1 ? 'The Claude tab was' : 'Claude tabs were'} resumed.` : message, 'info',
    back ? { label: 'Undo', run: () => void switchAccount(back.id, picked) } : undefined)
  return true
}

export async function saveCurrentAccount(): Promise<void> {
  handle(await api.accounts.saveCurrent())
}

/** The project a new Claude tab for signing in opens in: the focused pane's, else the first one. */
function loginProject(): string | null {
  const state = store.state
  const focused = state.panes.find((pane) => pane.id === state.focusedId)
  return focused?.projectId ?? state.settings.projects[0]?.id ?? null
}

/**
 * Adds another account (or renews `replaceId`'s login): main keeps the current login and signs Claude Code out on this
 * computer, then a new Claude tab asks for a login. Main notices the new login and saves it by itself.
 */
export async function addAccount(replaceId: string | null = null): Promise<void> {
  const replacing = findAccount(replaceId)
  const running = runningClaudeTabs().length
  const ok = await confirmDialog({
    title: replacing ? `Sign in again as ${accountName(replacing)}` : 'Add a Claude account',
    body: [
      report?.live ? `Dawsha keeps your current login (${report.live.email}) and signs Claude Code out on this computer. Nothing is revoked.` : 'Claude Code is not signed in right now.',
      'A new Claude tab opens: sign in there with the other account and Dawsha saves it as soon as the login completes.',
      running > 0 ? `Open Claude tabs stay signed out until you finish or cancel.` : ''
    ].filter(Boolean).join(' '),
    confirmLabel: 'Open Claude to sign in',
    danger: false
  })
  if (!ok) return
  const result = await api.accounts.beginAdd(replaceId)
  if (!handle(result, true)) return
  const project = loginProject()
  if (project) {
    await startSession(project, 'claude')
    toast('Sign in in the new Claude tab. If it does not ask, type /login.', 'info', { label: 'Cancel', run: () => void cancelAdd() })
  } else {
    toast('Open a terminal and run claude to sign in. Dawsha saves the login when it completes.', 'info', { label: 'Cancel', run: () => void cancelAdd() })
  }
}

export async function cancelAdd(): Promise<void> {
  handle(await api.accounts.cancelAdd())
}

export async function removeAccount(account: ClaudeAccount): Promise<void> {
  const active = report?.activeId === account.id
  const ok = await confirmDialog({
    title: `Remove ${accountName(account)}?`,
    body: active
      ? 'Dawsha forgets its saved login. Claude Code stays signed in with it until you switch.'
      : 'Dawsha forgets its saved login. To use it again you will have to sign in once more.',
    confirmLabel: 'Remove'
  })
  if (ok) handle(await api.accounts.remove(account.id))
}

/** Someone signed in outside Dawsha (for example /login in a tab): offer once to keep that login. */
function offerToSave(next: AccountsReport): void {
  if (!next.available || next.pendingAdd || !next.live || next.activeId || next.accounts.length === 0) return
  const email = next.live.email.toLowerCase()
  if (offered.has(email)) return
  offered.add(email)
  toast(`Claude Code is signed in as ${next.live.email}. Save it so you can switch back to it later?`, 'info', { label: 'Save account', run: () => void saveCurrentAccount() })
}

function showSuggestion(suggestion: AccountSuggestion): void {
  const target = findAccount(suggestion.toId)
  if (suggestion.switched) {
    // Automatic mode: main switched already; follow the open-tabs setting (it is never "ask" here).
    if (accountSettings().openTabs === 'restart') void restartClaudeTabs(runningClaudeTabs())
    const back = findAccount(suggestion.fromId)
    toast(suggestion.message, 'info', back ? { label: 'Undo', run: () => void switchAccount(back.id, 'leave') } : undefined)
    return
  }
  toast(suggestion.message, 'info', target ? { label: `Switch to ${accountName(target)}`, run: () => void switchAccount(target.id) } : { label: 'Accounts', run: () => openSettings('accounts') })
}

export function installAccounts(): void {
  api.accounts.onChanged(publish)
  api.accounts.onSuggestion(showSuggestion)
  void loadAccounts()
}
