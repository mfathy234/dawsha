import { installUsageSnapshot } from './usageSnapshot'
import { watchAgentRequests } from './agentApprovals'
import { recordNotification } from './notificationHistory'
import { installAgentDetection } from './agentDetection'
import { installSpendWarnings } from './spendActions'
import '@xterm/xterm/css/xterm.css'
import './styles.css'
import './components/controls.css'
import {
  flushWorkspace,
  attachRemoteSession,
  initWhatsNew,
  focusPane,
  handleTerminalExit,
  openOnboarding,
  openQuickPick,
  pollBranches,
  refreshAgentTools,
  refreshBridge,
  refreshGitChanges,
  restoreWorkspace,
  setClaudeSessions,
  saveSettings,
  setCodexSessions,
  setAgySessions,
  setStatusInfos,
  setUpdateState,
  showView,
  zoomPane
} from './actions'
import { CODEX_MARK } from '../shared/agents'
import { api } from './api'
import { installAttention } from './attention'
import { installSlowReport } from './slowReport'
import { installPrWatch } from './prWatch'
import { guardWindowDrops } from './fileDrop'
import { installOps } from './ops'
import { installProcessActivity } from './processActivity'
import { AppShell } from './components/appShell'
import { Companion } from './components/companion'
import { toast } from './components/toast'
import { runCliCommand } from './cliHost'
import { installMiniWindowSync } from './miniWindowSync'
import { installTodoFeed } from './todoFeed'
import { installBuiltinCommands } from './commands/builtin'
import { installCompareCommands } from './commands/compare'
import { installRelayCommands } from './commands/relay'
import { installRelay } from './relayActions'
import { installTurnChecksCommands } from './commands/turnChecks'
import { installHandoffCommands } from './commands/handoff'
import { installClosedSessionCommands } from './commands/closedSessions'
import { installLayoutCommands } from './commands/layouts'
import { installPresetCommands } from './commands/presets'
import { installWorktreeCleanupCommands } from './commands/worktreeCleanup'
import { installWorktreeNudge } from './worktreeCleanupActions'
import { installNotificationCommands } from './commands/notifications'
import { installSessionCareCommands } from './commands/sessionCare'
import { installSnooze } from './snooze'
import { installWhenDone } from './whenDone'
import { installOverlap } from './overlap'
import { installBroadcastQueue } from './broadcast'
import { installCatchUp } from './catchUp'
import { installNeedsNotices } from './needsNotice'
import { installNotificationStore } from './notificationStore'
import { installKeybindings } from './keybindingActions'
import { installClipboardCommands } from './commands/clipboard'
import { installClipboardTap } from './clipboardTap'
import { installReplayCommands } from './commands/replay'
import { installBlockCommands } from './commands/blocks'
import { installQueueRunner } from './automation/queueRunner'
import { installScheduler } from './automation/scheduler'
import { installSettingsTransferCommands } from './commands/settingsTransfer'
import { installKeyboard } from './keyboard'
import { installInputMode } from './inputMode'
import { store } from './state'
import { confirmQuitWithUnsavedFiles } from './files/filesActions'
import { applyBundleToAll, connectPtyStreams, setTerminalEvents } from './terminals'
import { applyTheme, onThemeChange, setAccentChoice, setTone } from './themeManager'
import { removeLegacyModelCache } from './legacyModelCache'
import './refine.css'
import './board.css'
import './pagesBoard.css'

const BRANCH_POLL_MS = 5000
const GIT_CHANGES_POLL_MS = 10_000

function paneOfTerm(termId: string): string | undefined {
  return store.state.panes.find((p) => p.tabs.some((t) => t.id === termId))?.id
}

async function clearLegacyModelCache(alreadyCleared: boolean): Promise<void> {
  if (alreadyCleared) return
  let removed: boolean
  try {
    removed = await removeLegacyModelCache()
  } catch (error) {
    console.warn('Could not clear the old speech model cache; it will be retried on the next start', error)
    return
  }
  // Settings are only written when a cache was actually removed, so a PC that never used dictation sees no change.
  if (removed) await saveSettings({ legacyModelCacheCleared: true })
}

async function boot(): Promise<void> {
  installInputMode()
  // Listen before asking, so a change while boot awaits (an update found at start) is not lost.
  // A change before the first answer is already in that answer, so it is applied only once the store is ready.
  api.onUpdateState((next) => { if (store.state.ready) setUpdateState(next) })
  const [loaded, info, sessions, codexSessions, agySessions, statusInfos, update] = await Promise.all([
    api.getSettings(),
    api.appInfo(),
    api.listSessions(),
    api.listCodexSessions(),
    api.listAgySessions(),
    api.listStatus(),
    api.getUpdateState()
  ])
  store.patch({ settings: loaded.settings, info, sessions, codexSessions, agySessions, update, ready: true })
  installAgentDetection(loaded.agentRules)
  const markStyle = document.documentElement.style
  markStyle.setProperty('--codex-bg', CODEX_MARK.background)
  markStyle.setProperty('--codex-fg', CODEX_MARK.color)
  setTone(loaded.settings.appearance.tone)
  setAccentChoice(loaded.settings.appearance.accent)
  applyTheme(loaded.settings.theme, true)
  onThemeChange(applyBundleToAll)

  const shell = new AppShell()
  const companion = new Companion()
  document.getElementById('app')?.append(shell.el, companion.el)
  const applyTagColors = (on: boolean): void => {
    if (on) delete document.documentElement.dataset.tagColors
    else document.documentElement.dataset.tagColors = 'off'
  }
  applyTagColors(store.state.settings.colorSessionsByTag)
  store.subscribe((state) => {
    applyTagColors(state.settings.colorSessionsByTag)
    shell.render(state)
    companion.update(state)
  })
  shell.render(store.state)
  companion.update(store.state)

  setTerminalEvents({
    onZoom: (termId, direction) => {
      const paneId = paneOfTerm(termId)
      if (paneId) zoomPane(paneId, direction)
    },
    onFocus: (termId) => {
      const paneId = paneOfTerm(termId)
      // Typing into the board's peek must not leave the board for the grid.
      if (paneId && store.state.boardPeekId === paneId && store.state.settings.sessionsLayout === 'board') return
      if (paneId) focusPane(paneId, true)
    }
  })
  connectPtyStreams(handleTerminalExit)
  api.onRemoteSessionStarted(attachRemoteSession)
  installMiniWindowSync()
  installTodoFeed()
  api.onSessions(setClaudeSessions)
  setStatusInfos(statusInfos)
  void refreshBridge()
  void refreshAgentTools(false)
  api.onStatus(setStatusInfos)
  api.onCodexSessions(setCodexSessions)
  api.onAgySessions(setAgySessions)
  setInterval(pollBranches, BRANCH_POLL_MS)
  setInterval(() => void refreshGitChanges(), GIT_CHANGES_POLL_MS)
  document.addEventListener('visibilitychange', () => {
    pollBranches()
    void refreshGitChanges()
  })
  await installNotificationStore()
  installAttention()
  installSlowReport()
  installPrWatch()
  installNeedsNotices()
  guardWindowDrops()
  installUsageSnapshot()
  installSpendWarnings()
  void installOps()
  installProcessActivity()
  installBuiltinCommands()
  installLayoutCommands()
  installPresetCommands()
  installWorktreeCleanupCommands()
  installNotificationCommands()
  installSessionCareCommands()
  installSnooze()
  installWhenDone()
  installOverlap()
  installBroadcastQueue()
  installCatchUp()
  installCompareCommands()
  installRelayCommands()
  installRelay()
  installTurnChecksCommands()
  installHandoffCommands()
  installClosedSessionCommands()
  installReplayCommands()
  installBlockCommands()
  installSettingsTransferCommands()
  installKeybindings()
  installClipboardCommands()
  installClipboardTap()
  installKeyboard()
  initWhatsNew()
  api.onFlushRequest(flushWorkspace)
  api.onCloseCheck(confirmQuitWithUnsavedFiles)
  api.onCliRun(runCliCommand)
  api.onDesktopNewSession(openQuickPick)
  api.onCliNotice((text, ok) => toast(text, ok ? 'info' : 'error'))
  api.onAgentControlLog((message, kind) => void recordNotification(message, kind))
  watchAgentRequests()
  if (loaded.warning) toast(loaded.warning, 'info')
  if (!loaded.settings.onboardingDismissed && loaded.settings.projects.length === 0) openOnboarding()
  void clearLegacyModelCache(loaded.settings.legacyModelCacheCleared)
  await restoreWorkspace()
  const { homeLayout, projects } = store.state.settings
  if (homeLayout.openOnStart && projects.length > 0 && info.homeOnStart !== false) showView('home')
  installScheduler()
  installQueueRunner()
  installWorktreeNudge()
  api.cliReady()
  document.documentElement.dataset.ready = 'true'
}

boot().catch((error: unknown) => {
  console.error(error)
  toast(`Dawsha could not start: ${(error as Error).message}`)
})
