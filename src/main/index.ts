import { join, resolve } from 'node:path'
import { realpathSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
import { BrowserWindow, Menu, app, ipcMain, net, powerMonitor, protocol, session } from 'electron'
import { IPC } from '../shared/ipc'
import { AgentControl } from './agentControl'
import { cliLauncherPath } from './cliLauncher'
import { PaneRegistry } from './paneRegistry'
import { CodexWatcher } from './codexWatcher'
import { AgyWatcher } from './agyWatcher'
import { registerIpc } from './ipc'
import { areaShutdowns } from './areaShutdown'
import { lspService } from './lsp/instance'
import { flushLocalHistory } from './localHistory/service'
import { devPorts, useDevPortRoots } from './devPortsService'
import { stopCodeNavigation } from './codeNav'
import { closeAgentFiles, refreshAgentFiles } from './agentFiles'
import { notifyUser, handleNotificationActivation } from './desktop'
import { NOTIFICATION_SCHEME, type NotificationAnswer } from '../shared/notificationAction'
import { handleDesktopLaunch, installDesktopLaunch, refreshJumpList } from './desktopLaunch'
import { PREVIEW_SCHEME } from './filePreviewServer'
import { registerRunIpc } from './runCommands'
import { registerToolsIpc } from './toolsIpc'
import { registerPrWatchIpc } from './prWatchIpc'
import { registerAppToolsIpc } from './appToolsIpc'
import { registerTurnIpc } from './turnIpc'
import { installAwayWatcher } from './awayWatcher'
import { registerMcpIpc } from './mcpIpc'
import { installHttp } from './http/runtime'
import { installDevops } from './devops/runtime'
import { registerCryptoToolIpc } from './cryptoToolIpc'
import { HttpAgentBridge } from './http/agentBridge'
import { registerAgentFeaturesIpc } from './agentFeatures'
import { recordAccountStatus, registerAccountsIpc } from './accounts/accountsIpc'
import { installMiniWindow } from './miniWindow'
import { installTodoFeed } from './todoFeed'
import { PtyManager } from './ptyManager'
import { configurePendingWorktrees } from './worktreeSetupPending'
import { Recorder } from './recorder'
import { RecordingService } from './recordings'
import { SessionsWatcher } from './sessionsWatcher'
import { denyPermissionRequests } from './mediaPermissions'
import { SettingsStore } from './settingsStore'
import { StatusWatcher } from './statusWatcher'
import { OpsWatcher } from './opsWatcher'
import { bridgeDirs, claudeSettingsPath, legacyUserDataDir, opsDirs } from './paths'
import { platformExecutableDirs, resolveExecutable } from './executables'
import { migrateLegacyUserData } from './userDataMigration'
import { CliRunner } from './cliRunner'
import { MissionAgentBridge } from './missions/agentBridge'
import { startCliServer, stopCliServer } from './cliServer'
import { setupUpdates } from './updates'
import { UsageService } from './usage'
import type { UpdateController } from './updateController'
import { killAppUtilityChildren } from './childProcesses'
import { ProjectIcons } from './projectIcons'
import { createQuitLog } from './quitLog'
import { setVisibilityProbe } from './watchBackoff'
import { startQuitWatchdog } from './quitWatchdog'
import { requestCloseCheck } from './closeCheck'
import { FLUSH_TIMEOUT_MS, HARD_DEADLINE_MS, WATCHDOG_GRACE_MS, armHardDeadline, exitProcess, runPhases, runQuit, stopAllServices, type ShutdownDeps } from './shutdown'
import { isPrivateRemoteBuild, isRemoteControlBuild } from '../shared/remoteBuild'
import { closeBehavior, startHidden } from '../shared/desktopSettings'
import { trayAvailable } from './trayState'
import { installLimitNotifications } from './limitNotifications'
import { installSlowLog } from './slowLog'

const IMAGE_SCHEME = 'dawsha-image'
const quitLog = createQuitLog()

if (process.platform === 'win32') app.setAppUserModelId('io.github.mfathy234.dawsha')

if (process.env.DAWSHA_USER_DATA) app.setPath('userData', process.env.DAWSHA_USER_DATA)

protocol.registerSchemesAsPrivileged([
  { scheme: IMAGE_SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true } },
  { scheme: PREVIEW_SCHEME, privileges: { standard: true, secure: true } }
])

let mainWindow: BrowserWindow | null = null
let cli: CliRunner | null = null
let updates: UpdateController | null = null
let quitting = false
let checkingQuit = false
let rendererReady = false
const pendingNotificationClicks: { paneId: string; answer?: NotificationAnswer }[] = []

const gotLock = app.requestSingleInstanceLock()

if (!gotLock) {
  app.exit(0)
} else {
  app.on('second-instance', (_event, argv, workingDirectory) => {
    if (handleNotificationActivation(argv, () => mainWindow, routeNotificationClick)) return
    if (handleDesktopLaunch(argv)) return
    if (!mainWindow || mainWindow.isDestroyed()) return
    // A second sign-in launch (--hidden) must not pull a running window out of the tray.
    if (!argv.includes('--hidden')) {
      if (mainWindow.isMinimized()) mainWindow.restore()
      mainWindow.show()
      mainWindow.focus()
    }
    void cli?.executeFromArgv(argv, workingDirectory)
  })
}

function flushRenderer(): Promise<void> {
  const window = mainWindow
  if (!window || window.isDestroyed()) return Promise.resolve()
  return new Promise((resolve) => {
    const finish = (): void => {
      clearTimeout(timer)
      ipcMain.removeListener(IPC.flushDone, finish)
      resolve()
    }
    const timer = setTimeout(finish, FLUSH_TIMEOUT_MS)
    ipcMain.once(IPC.flushDone, finish)
    window.webContents.send(IPC.flushRequest)
  })
}

// Asks the page whether the app may close (unsaved Files tabs ask the user); a page that is not there answers yes.
function askMayClose(): Promise<boolean> {
  const window = mainWindow
  if (!window || window.isDestroyed() || !rendererReady) return Promise.resolve(true)
  // Quit can come from the tray; any unsaved-files confirmation must be reachable.
  if (!window.isVisible()) {
    if (window.isMinimized()) window.restore()
    if (process.env.DAWSHA_OFFSCREEN === '1') window.showInactive()
    else { window.show(); window.focus() }
  }
  return requestCloseCheck(ipcMain, window.webContents, quitLog)
}

function terminateProcess(code: number): void {
  killAppUtilityChildren(app.getAppMetrics(), process.pid, quitLog)
  exitProcess(code, { exit: (value) => app.exit(value), log: quitLog })
}

function send(channel: string, ...args: unknown[]): void {
  if (mainWindow && !mainWindow.isDestroyed()) mainWindow.webContents.send(channel, ...args)
}

function routeNotificationClick(paneId: string, answer?: NotificationAnswer): void {
  if (!mainWindow || mainWindow.isDestroyed()) return
  if (!rendererReady) {
    pendingNotificationClicks.push({ paneId, answer })
    return
  }
  send(IPC.notifyClick, paneId, answer)
}

ipcMain.on(IPC.cliReady, () => {
  rendererReady = true
  for (const { paneId, answer } of pendingNotificationClicks.splice(0)) send(IPC.notifyClick, paneId, answer)
})

function createWindow(settings: SettingsStore, hidden: boolean): BrowserWindow {
  rendererReady = false
  // Automated tests set DAWSHA_OFFSCREEN=1: the window renders as usual but off-screen, out of the taskbar and
  // without taking focus, so test runs do not pop windows up on the user's desktop.
  const offscreen = process.env.DAWSHA_OFFSCREEN === '1'
  const window = new BrowserWindow({
    ...(offscreen ? { x: -32000, y: -32000, skipTaskbar: true, show: false } : {}),
    show: false,
    width: 1440,
    height: 900,
    minWidth: 960,
    minHeight: 600,
    title: 'Dawsha',
    icon: join(app.getAppPath(), 'build', 'icon.png'),
    backgroundColor: '#0c0e12',
    autoHideMenuBar: true,
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true
    }
  })
  // Hidden from the start, the page still owns session state, Mini publishing and saving.
  if (hidden) window.webContents.backgroundThrottling = false
  else {
    if (offscreen) window.showInactive()
    else window.show()
  }
  window.webContents.on('did-start-loading', () => {
    if (mainWindow === window) rendererReady = false
  })
  window.webContents.on('render-process-gone', () => {
    if (mainWindow === window) rendererReady = false
  })
  window.on('close', (event) => {
    if (quitting) return
    event.preventDefault()
    if (checkingQuit) return
    if (closeBehavior(settings.get().desktop.closeBehavior, quitting, trayAvailable()) === 'quit') {
      app.quit()
      return
    }
    window.hide()
    if (!settings.get().trayNoticeShown) {
      try { settings.update({ trayNoticeShown: true }) } catch (error) { console.warn('Could not save tray notice preference', error) }
      notifyUser(() => window, { paneId: '', title: 'Dawsha is still running in the tray', body: 'Choose Show Dawsha from the tray to return.', sound: settings.get().sessionInfo.sound, flash: false }, () => undefined)
    }
  })
  window.on('focus', () => window.flashFrame(false))
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  window.webContents.on('will-navigate', (event) => event.preventDefault())
  // Electron shows no context menu by default; offer Copy / Cut / Paste / Select all only where they apply
  window.webContents.on('context-menu', (_event, params) => {
    if (!params.selectionText && !params.isEditable) return
    const items = params.isEditable
      ? [{ role: 'cut' as const }, { role: 'copy' as const }, { role: 'paste' as const }, { type: 'separator' as const }, { role: 'selectAll' as const }]
      : [{ role: 'copy' as const }, { type: 'separator' as const }, { role: 'selectAll' as const }]
    Menu.buildFromTemplate(items).popup({ window })
  })
  if (process.env.ELECTRON_RENDERER_URL) void window.loadURL(process.env.ELECTRON_RENDERER_URL)
  else void window.loadFile(join(__dirname, isPrivateRemoteBuild ? '../renderer-private/index.html' : '../renderer/index.html'))
  return window
}

function registerImageProtocol(settings: SettingsStore): void {
  const icons = new ProjectIcons()
  protocol.handle(IMAGE_SCHEME, async (request) => {
    const url = new URL(request.url)
    if (url.hostname === 'project') {
      const project = settings.get().projects.find((item) => item.id === decodeURIComponent(url.pathname.slice(1)))
      const iconPath = project ? icons.pathFor(project) : null
      if (!iconPath) return new Response('No project icon', { status: 404 })
      return net.fetch(pathToFileURL(iconPath).toString(), { bypassCustomProtocolHandlers: true })
    }
    const path = settings.get().theme.image.path
    if (!path) return new Response('No background image', { status: 404 })
    return net.fetch(pathToFileURL(path).toString(), { bypassCustomProtocolHandlers: true })
  })
}

app.whenReady().then(async () => {
  if (!gotLock) return
  Menu.setApplicationMenu(null)
  const stopSlowLog = installSlowLog()
  app.on('will-quit', stopSlowLog)
  denyPermissionRequests()
  const userData = app.getPath('userData')
  const legacyDir = legacyUserDataDir()
  const migration = legacyDir
    ? migrateLegacyUserData({
        legacyDir,
        newDir: userData,
        claudeSettingsPath: claudeSettingsPath(),
        nodePath: resolveExecutable(process.platform === 'win32' ? 'node.exe' : 'node', platformExecutableDirs())
      })
    : null
  const store = new SettingsStore(join(userData, 'settings.json'))
  const loaded = store.load()
  const warning = [migration?.note, loaded.warning].filter(Boolean).join(' ') || null
  const remoteTerminals = isRemoteControlBuild
    ? new (await import('./remoteTerminalState')).RemoteTerminalState()
    : null
  const recorder = new Recorder({
    root: join(userData, 'recordings'),
    enabled: () => store.get().recordings.enabled
  })
  const recordings = new RecordingService(join(userData, 'recordings'), recorder, () => store.get().recordings)
  configurePendingWorktrees(store.get().pendingWorktreeSetups, (entries) => {
    store.update({ pendingWorktreeSetups: entries })
  })
  const paneRegistry = new PaneRegistry(cliLauncherPath())
  const ptys = new PtyManager({
    onData: (id, data) => { devPorts.noteOutput(id, data); send(IPC.ptyData, id, data) },
    onExit: (id, code) => send(IPC.ptyExit, id, code),
    onSetup: (id, state, pid) => send(IPC.ptySetupChanged, id, state, pid)
  }, remoteTerminals, {
    recorder,
    projectName: (projectId) => store.get().projects.find((project) => project.id === projectId)?.name ?? ''
  }, (repo, projectId) => {
    const canonical = (folder: string): string => {
      try { return realpathSync.native(folder).toLowerCase() } catch { return resolve(folder).toLowerCase() }
    }
    const source = canonical(repo)
    const projects = store.get().projects
    const project = projects.find((item) => item.id === projectId && canonical(item.folder) === source) ?? projects.find((item) => canonical(item.folder) === source)
    return project?.worktreeSetup?.command ?? ''
  }, paneRegistry)
  const watcher = new SessionsWatcher((sessions) => { send(IPC.sessionsUpdate, sessions); refreshAgentFiles() })
  const codexWatcher = new CodexWatcher((sessions) => { send(IPC.codexUpdate, sessions); refreshAgentFiles() })
  // Antigravity (agy) conversations, shaped like Codex sessions.
  const agyWatcher = new AgyWatcher((sessions) => { send(IPC.agyUpdate, sessions); refreshAgentFiles() })
  const usage = new UsageService(join(userData, 'usage-history.json'))
  usage.load()
  const statusWatcher = new StatusWatcher(bridgeDirs(app.getPath('userData')).statusDir, (infos) => {
    send(IPC.statusUpdate, infos)
    usage.recordStatus(infos)
    recordAccountStatus(infos)
  })
  const opsWatcher = new OpsWatcher(opsDirs(), (snapshots) => send(IPC.opsUpdate, snapshots))
  const remoteAccess = isRemoteControlBuild
    ? (await import('./remoteAccessController')).createRemoteAccessController({
        userDataDir: userData,
        assetDirectory: join(__dirname, isPrivateRemoteBuild ? '../renderer-private' : '../renderer'),
        settings: store,
        ptys,
        getWindow: () => mainWindow,
        idleSeconds: () => powerMonitor.getSystemIdleTime(),
        notify: (title, body) => notifyUser(() => mainWindow, { paneId: '', title, body, sound: false }, () => undefined)
      })
    : undefined
  if (remoteAccess) {
    powerMonitor.on('resume', () => remoteAccess.onSystemResume())
    powerMonitor.on('unlock-screen', () => remoteAccess.onSystemResume())
  }
  registerImageProtocol(store)
  useDevPortRoots(() => ptys.activityRoots())
  const { missions } = registerIpc(() => mainWindow, routeNotificationClick, store, ptys, statusWatcher, opsWatcher, usage, warning, remoteAccess, recordings)
  const stopRunCommands = registerRunIpc(() => mainWindow, store)
  const closeBrowserPane = registerToolsIpc(() => mainWindow, store)
  const stopTurnChecks = registerTurnIpc(() => mainWindow, store)
  registerMcpIpc(() => mainWindow, store)
  const http = installHttp(() => mainWindow, store, userData)
  const devops = installDevops(() => mainWindow, store, userData)
  const flushAppTools = registerAppToolsIpc(() => mainWindow, userData, store)
  app.on('will-quit', flushAppTools)
  const stopCryptoTool = registerCryptoToolIpc(() => mainWindow, userData)
  const stopPrWatch = registerPrWatchIpc(() => mainWindow, store, devops.directory)
  ptys.useHttpMcp(http.mcp)
  registerAgentFeaturesIpc(() => mainWindow)
  const accountsIpc = registerAccountsIpc({ getWindow: () => mainWindow, userData, settings: () => store.get().accounts })
  app.on('will-quit', () => { void accountsIpc.stop() })
  recordings.startSchedule()
  mainWindow = createWindow(store, startHidden(process.argv, process.platform, store.get().desktop, false))
  // Test sandboxes and dev runs must not replace the installed app's registered protocol handler.
  const registerProtocol = app.isPackaged || process.env.DAWSHA_REGISTER_PROTOCOL === '1'
  if (process.platform === 'win32' && registerProtocol && !process.env.DAWSHA_NOTIFY_LOG) {
    if (process.defaultApp && process.argv[1]) app.setAsDefaultProtocolClient(NOTIFICATION_SCHEME, process.execPath, [resolve(process.argv[1])])
    else if (!process.defaultApp) app.setAsDefaultProtocolClient(NOTIFICATION_SCHEME)
  }
  const stopMiniWindow = installMiniWindow(mainWindow, store)
  const stopTodoFeed = installTodoFeed(mainWindow)
  setVisibilityProbe(() => mainWindow)
  const stopAwayWatcher = installAwayWatcher(() => mainWindow)
  // Without a tray icon a hidden window could never be brought back.
  if (!trayAvailable() && !mainWindow.isVisible()) mainWindow.show()
  const stopLimitNotifications = installLimitNotifications(() => mainWindow, store, usage, statusWatcher)
  cli = new CliRunner(() => mainWindow)
  const agentControl = new AgentControl({
    settings: () => store.get(),
    panes: paneRegistry,
    forward: (command, limitMs) => (cli as CliRunner).forward(command, limitMs),
    log: (message, kind) => send(IPC.agentControlLog, message, kind)
  })
  paneRegistry.onRelease((identity) => agentControl.forgetPane(identity.paneId))
  cli.useAgentControl((request) => agentControl.handle(request))
  const missionAgents = new MissionAgentBridge({ panes: paneRegistry, settings: () => store.get(), missions: missions.service })
  cli.useMissions((request) => missionAgents.handle(request))
  paneRegistry.onRelease((identity) => missionAgents.forgetPane(identity.paneId))
  const httpAgents = new HttpAgentBridge({
    api: http.service, panes: paneRegistry, settings: () => store.get().http,
    startRun: (config, caller) => http.service.startAgentRun(config, caller),
    approveMutation: input => http.service.approvalManager.authorize(input)
  })
  cli.useHttp(request => httpAgents.handle(request))
  paneRegistry.onRelease(identity => { httpAgents.forgetPane(identity.paneId); http.service.approvalManager.forgetPane(identity.paneId) })
  let pendingHttp = new Set<string>()
  http.service.onApproval(approvals => {
    for (const approval of approvals) if (!pendingHttp.has(approval.id)) {
      notifyUser(() => mainWindow, { paneId: approval.caller.paneId, title: 'HTTP request needs approval', body: `${approval.method} ${approval.url}`, sound: false }, () => routeNotificationClick(approval.caller.paneId))
    }
    pendingHttp = new Set(approvals.map(approval => approval.id))
  })
  installDesktopLaunch(() => store.get(), cli)
  refreshJumpList(store.get())
  const cliServer = startCliServer((request) => (cli as CliRunner).execute(request))
  app.on('will-quit', () => { void stopCliServer(cliServer) })
  if (!handleNotificationActivation(process.argv, () => mainWindow, routeNotificationClick) && !handleDesktopLaunch(process.argv)) void cli.executeFromArgv(process.argv, process.cwd())
  mainWindow.webContents.once('did-finish-load', () => {
    watcher.start()
    codexWatcher.start()
    agyWatcher.start()
    statusWatcher.start()
    opsWatcher.start()
  })
  const shutdownDeps: ShutdownDeps = {
    log: quitLog,
    stopServices: () => stopAllServices([
      ['Mini window', stopMiniWindow], ['to-do feed', stopTodoFeed], ['away watcher', stopAwayWatcher], ['CLI bridge', () => stopCliServer(cliServer)],
      ['limit notifications', stopLimitNotifications],
      ['HTTP workspace', () => http.stop()],
      ['saved crypto keys', stopCryptoTool],
      ['code navigation', stopCodeNavigation], ['browser pane', closeBrowserPane], ['pull request watch', stopPrWatch], ['devops', devops.stop],
      ['sessions watcher', () => watcher.stop()], ['agent files', closeAgentFiles],
      ['Codex watcher', () => codexWatcher.stop()], ['Antigravity watcher', () => agyWatcher.stop()],
      ['status watcher', () => statusWatcher.stop()], ['ops watcher', () => opsWatcher.stop()],
      ['updates', () => updates?.stop()], ['usage', () => usage.flush()],
      ['recording schedule', () => recordings.stopSchedule()],
      ['run commands', stopRunCommands], ['turn checks', stopTurnChecks],
      ['language servers', () => lspService.shutdown()],
      ...areaShutdowns(),
      ['Remote Control', () => remoteAccess?.stop()],
      ['Chromium connections', () => session.defaultSession.closeAllConnections()]
    ], quitLog),
    flushRenderer,
    flushStorage: async () => {
      try { store.flushSync() } catch (error) { quitLog(`settings flush failed: ${(error as Error).message}`) }
      try { flushAppTools() } catch (error) { quitLog(`app tools flush failed: ${(error as Error).message}`) }
      try { flushLocalHistory() } catch (error) { quitLog(`local history flush failed: ${(error as Error).message}`) }
      await recorder.closeAll()
      session.defaultSession.flushStorageData()
      await session.defaultSession.cookies.flushStore()
    },
    terminateAll: (timeoutMs) => ptys.terminateAll(timeoutMs, quitLog),
    finish: () => {
      if (!updates?.installOnQuit()) terminateProcess(0)
    },
    exit: terminateProcess
  }
  const armWatchdog = (): void => {
    startQuitWatchdog({ ms: HARD_DEADLINE_MS + WATCHDOG_GRACE_MS })
  }
  const shutdown = async (): Promise<void> => {
    armWatchdog()
    armHardDeadline(shutdownDeps)
    await runPhases(shutdownDeps)
  }
  updates = setupUpdates({
    settings: store,
    send,
    shutdown,
    autoUpdates: !isPrivateRemoteBuild,
    mayQuit: askMayClose,
    markQuitting: () => {
      quitting = true
    }
  })
  app.on('before-quit', (event) => {
    quitLog(`before-quit fired (already quitting: ${quitting})`)
    if (quitting) return
    event.preventDefault()
    if (checkingQuit) return
    checkingQuit = true
    void askMayClose().then((ok) => {
      checkingQuit = false
      if (!ok) return
      quitting = true
      armWatchdog()
      void runQuit(shutdownDeps)
    })
  })
  app.on('will-quit', () => {
    quitLog('will-quit')
    killAppUtilityChildren(app.getAppMetrics(), process.pid, quitLog)
  })
  app.on('quit', () => quitLog('quit'))
})

app.on('activate', () => {
  if (!mainWindow || mainWindow.isDestroyed()) return
  if (mainWindow.isMinimized()) mainWindow.restore()
  mainWindow.show()
  mainWindow.focus()
})
app.on('window-all-closed', () => { app.quit() })
