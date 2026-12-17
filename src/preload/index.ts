import { contextBridge, ipcRenderer, webUtils } from 'electron'
import { createRunPreload } from './runCommands'
import { createFilesToolsPreload } from './filesTools'
import { createAreaPreload } from './areas'
import { createPrWatchPreload } from './prWatch'
import { createAppToolsPreload } from './appTools'
import { createTurnPreload } from './turn'
import { createMcpPreload } from './mcp'
import { createHttpPreload } from './http'
import { createDevopsPreload } from './devops'
import { createCryptoToolPreload } from './cryptoTool'
import { createAgentFeaturesPreload } from './agentFeatures'
import { createAccountsPreload } from './accounts'
import { createChatPreload } from './chat'
import { createInventoryPreload } from './inventory'
import { MINI_IPC } from '../shared/miniWindow'
import { TODO_FEED_IPC } from '../shared/todoFeed'
import { AWAY_IPC, isAwayChange } from '../shared/away'
import type { GridApi } from '../shared/api'
import { IPC } from '../shared/ipc'
import { isRemoteControlBuild } from '../shared/remoteBuild'
import type { OpsSnapshot } from '../shared/opsFeed'
import type { UpdateState } from '../shared/updates'
import type { RemoteAccessState, CodexSession, SessionFile, StatusInfo, RemoteSessionStarted } from '../shared/types'

function subscribe<T extends unknown[]>(channel: string, listener: (...args: T) => void): () => void {
  const handler = (_event: Electron.IpcRendererEvent, ...args: unknown[]): void => listener(...(args as T))
  ipcRenderer.on(channel, handler)
  return () => ipcRenderer.removeListener(channel, handler)
}

async function invokeRemote(channel: string, ...args: unknown[]): Promise<RemoteAccessState> {
  let result: { ok: true; state: RemoteAccessState } | { ok: false; error: string }
  try {
    result = await ipcRenderer.invoke(channel, ...args)
  } catch {
    throw new Error('Remote Access could not be reached. Try again in a moment.')
  }
  if (!result.ok) throw new Error(result.error)
  return result.state
}

const api: GridApi = {
  miniWindow: {
    toggle: () => ipcRenderer.send(MINI_IPC.toggle),
    publish: snapshot => ipcRenderer.send(MINI_IPC.publish, snapshot),
    onAction: listener => subscribe(MINI_IPC.action, listener),
    onVisibility: listener => subscribe(MINI_IPC.visibility, listener),
    onBounds: listener => subscribe(MINI_IPC.bounds, listener),
    plans: requests => ipcRenderer.invoke(MINI_IPC.plans, requests),
    pip: message => ipcRenderer.send(MINI_IPC.pip, message)
  },
  todoFeed: {
    watch: requests => ipcRenderer.send(TODO_FEED_IPC.watch, requests),
    onChanges: listener => subscribe(TODO_FEED_IPC.changes, listener)
  },
  runs: createRunPreload(),
  tools: createFilesToolsPreload(),
  ...createAreaPreload(),
  prWatch: createPrWatchPreload(),
  appTools: createAppToolsPreload(),
  turn: createTurnPreload(),
  mcp: createMcpPreload(),
  http: createHttpPreload(),
  devops: createDevopsPreload(),
  cryptoTool: createCryptoToolPreload(),
  agentFeatures: createAgentFeaturesPreload(),
  missions: {
    inspect: ids => ipcRenderer.invoke('missions:inspect',ids),
    save: (plan,ids,existingId,revision) => ipcRenderer.invoke('missions:save',plan,ids,existingId,revision),
    command: (id,revision,action,taskId,workerId) => ipcRenderer.invoke('missions:command',id,revision,action,taskId,workerId),
    list: () => ipcRenderer.invoke('missions:list'),
    // Missions v2: task branch diff and merge-back
    diff: (id,taskId) => ipcRenderer.invoke('missions:diff',id,taskId),
    merge: (id,taskId) => ipcRenderer.invoke('missions:merge',id,taskId)
  },
  accounts: createAccountsPreload(),
  chat: createChatPreload(),
  inventory: createInventoryPreload(),
  ...(isRemoteControlBuild ? {
    remoteAccess: {
      getState: () => ipcRenderer.invoke(IPC.remoteAccessGet),
      enable: () => invokeRemote(IPC.remoteAccessEnable),
      disable: () => invokeRemote(IPC.remoteAccessDisable),
      verify: () => invokeRemote(IPC.remoteAccessVerify),
      reconnect: () => invokeRemote(IPC.remoteAccessReconnect),
      refreshPairing: () => invokeRemote(IPC.remoteAccessPairing),
      setPermissions: (patch) => invokeRemote(IPC.remoteAccessPermissions, patch),
      setAllowedEmail: (email) => invokeRemote(IPC.remoteAccessEmail, email),
      revokeDevice: (id) => invokeRemote(IPC.remoteAccessRevoke, id),
      recordApproval: (terminalId, allowed, tail) => ipcRenderer.invoke(IPC.remoteApprovalAnswered, terminalId, allowed, tail)
    }
  } : {}),
  getLoginItem: () => ipcRenderer.invoke(IPC.loginItemGet),
  setLoginItem: (enabled) => ipcRenderer.invoke(IPC.loginItemSet, enabled),
  quit: () => ipcRenderer.send(IPC.quit),
  getSettings: () => ipcRenderer.invoke(IPC.settingsGet),
  listLayoutSnapshots: () => ipcRenderer.invoke(IPC.layoutSnapshotsList),
  agentSkillStatus: () => ipcRenderer.invoke(IPC.agentSkillStatus),
  agentSkillInstall: () => ipcRenderer.invoke(IPC.agentSkillInstall),
  agentSkillRemove: () => ipcRenderer.invoke(IPC.agentSkillRemove),
  onAgentControlLog: (listener) => subscribe<[string, 'info' | 'error']>(IPC.agentControlLog, listener),
  agentRulesInfo: () => ipcRenderer.invoke(IPC.agentRulesInfo),
  openAgentRules: () => ipcRenderer.invoke(IPC.agentRulesOpen),
  reloadAgentRules: () => ipcRenderer.invoke(IPC.agentRulesReload),
  updateSettings: (patch) => ipcRenderer.invoke(IPC.settingsUpdate, patch),
  exportSettings: () => ipcRenderer.invoke(IPC.settingsExport),
  readSettingsImport: () => ipcRenderer.invoke(IPC.settingsImportRead),
  pickFolder: () => ipcRenderer.invoke(IPC.pickFolder),
  pickImage: () => ipcRenderer.invoke(IPC.pickImage),
  pickProjectIcon: () => ipcRenderer.invoke(IPC.pickProjectIcon),
  detectedProjectIcon: (folder) => ipcRenderer.invoke(IPC.detectedProjectIcon, folder),
  pathForFile: (file) => webUtils.getPathForFile(file),
  checkFolder: (path) => ipcRenderer.invoke(IPC.checkFolder, path),
  gitBranch: (folder) => ipcRenderer.invoke(IPC.gitBranch, folder),
  projectGroups: () => ipcRenderer.invoke(IPC.projectGroups),
  listSessions: () => ipcRenderer.invoke(IPC.sessionsList),
  onSessions: (listener) => subscribe<[SessionFile[]]>(IPC.sessionsUpdate, listener),
  listCodexSessions: () => ipcRenderer.invoke(IPC.codexList),
  onCodexSessions: (listener) => subscribe<[CodexSession[]]>(IPC.codexUpdate, listener),
  listAgySessions: () => ipcRenderer.invoke(IPC.agyList),
  onAgySessions: (listener) => subscribe<[CodexSession[]]>(IPC.agyUpdate, listener),
  listStatus: () => ipcRenderer.invoke(IPC.statusList),
  onStatus: (listener) => subscribe<[StatusInfo[]]>(IPC.statusUpdate, listener),
  listOps: () => ipcRenderer.invoke(IPC.opsList),
  onOps: (listener) => subscribe<[OpsSnapshot[]]>(IPC.opsUpdate, listener),
  trackOps: (sessionIds) => ipcRenderer.send(IPC.opsTrack, sessionIds),
  gitChanges: (folder) => ipcRenderer.invoke(IPC.gitChanges, folder),
  gitFiles: (folder) => ipcRenderer.invoke(IPC.gitFiles, folder),
  gitStatus: (folder) => ipcRenderer.invoke(IPC.gitStatus, folder),
  gitCommit: (request) => ipcRenderer.invoke(IPC.gitCommit, request),
  gitPush: (folder) => ipcRenderer.invoke(IPC.gitPush, folder),
  gitDiscard: (request) => ipcRenderer.invoke(IPC.gitDiscard, request),
  gitDiff: (folder, path) => ipcRenderer.invoke(IPC.gitDiff, folder, path),
  gitDiffSince: (folder, path, baseline) => ipcRenderer.invoke(IPC.gitDiffSince, folder, path, baseline),
  gitBaseline: (folder) => ipcRenderer.invoke(IPC.gitBaseline, folder),
  gitSessionStatus: (folder, baseline) => ipcRenderer.invoke(IPC.gitSessionStatus, folder, baseline),
  checkpointPrepare: (folder, sessionId) => ipcRenderer.invoke(IPC.checkpointPrepare, folder, sessionId),
  listCheckpoints: (folder, sessionId, messageIds) => ipcRenderer.invoke(IPC.checkpointsList, folder, sessionId, messageIds),
  rewindInfo: (folder, sessionId, ref, files) => ipcRenderer.invoke(IPC.checkpointRewindInfo, folder, sessionId, ref, files),
  checkpointToWorktree: (folder, sessionId, ref, worktree) => ipcRenderer.invoke(IPC.checkpointToWorktree, folder, sessionId, ref, worktree),
  restoreCheckpoint: (folder, sessionId, ref, paths) => ipcRenderer.invoke(IPC.checkpointRestore, folder, sessionId, ref, paths),
  projectFiles: (folder) => ipcRenderer.invoke(IPC.projectFiles, folder),
  projectFile: (folder, path) => ipcRenderer.invoke(IPC.projectFile, folder, path),
  writeProjectFile: (folder, path, text, expectedMtime) => ipcRenderer.invoke(IPC.projectFileWrite, folder, path, text, expectedMtime),
  fileAgainstBase: (folder, path) => ipcRenderer.invoke(IPC.projectFileBase, folder, path),
  watchFiles: (folder) => ipcRenderer.invoke(IPC.filesWatch, folder),
  unwatchFiles: (folder) => ipcRenderer.invoke(IPC.filesUnwatch, folder),
  onFilesWatchFailed: (listener) => subscribe<[string]>(IPC.filesWatchFailed, listener),
  onFilesChanged: (listener) => subscribe<[string, string[]]>(IPC.filesChanged, listener),
  gitSync: (folder) => ipcRenderer.invoke(IPC.gitSync, folder),
  gitBranches: (folder) => ipcRenderer.invoke(IPC.gitBranches, folder),
  gitQuick: (request) => ipcRenderer.invoke(IPC.gitQuick, request),
  gitDirty: (folder) => ipcRenderer.invoke(IPC.gitDirty, folder),
  gitUntrackedFolders: (folder) => ipcRenderer.invoke(IPC.gitUntrackedFolders, folder),
  gitIgnoreAdd: (request) => ipcRenderer.invoke(IPC.gitIgnoreAdd, request),
  listResumable: (agent, folder) => ipcRenderer.invoke(IPC.resumeList, agent, folder),
  listAllResumable: (query) => ipcRenderer.invoke(IPC.resumeAll, query),
  quickOpen: (kind, folder) => ipcRenderer.invoke(IPC.quickOpen, kind, folder),
  findSolution: (folder) => ipcRenderer.invoke(IPC.findSolution, folder),
  existingFiles: (folder, candidates) => ipcRenderer.invoke(IPC.filesExist, folder, candidates),
  openFile: (folder, ref) => ipcRenderer.invoke(IPC.filesOpen, folder, ref),
  openFileInVsCode: (folder, path, line) => ipcRenderer.invoke(IPC.filesOpenVsCode, folder, path, line),
  revealProjectPath: (folder, path) => ipcRenderer.invoke(IPC.filesReveal, folder, path),
  filesWorkspaces: (projectId, folder) => ipcRenderer.invoke(IPC.filesWorkspaces, projectId, folder),
  trashProjectPath: (folder, path) => ipcRenderer.invoke(IPC.filesTrash, folder, path),
  searchFiles: (folder, request) => ipcRenderer.invoke(IPC.filesSearch, folder, request),
  codeNav: (folder, request) => ipcRenderer.invoke(IPC.codeNav, folder, request),
  codeNavStatus: (folder, path) => ipcRenderer.invoke(IPC.codeNavStatus, folder, path),
  codeNavRestart: (folder, path) => ipcRenderer.invoke(IPC.codeNavRestart, folder, path),
  codeNavInstall: () => ipcRenderer.invoke(IPC.codeNavInstall),
  hover: (folder, request) => ipcRenderer.invoke(IPC.hover, folder, request),
  renameSymbol: (folder, request) => ipcRenderer.invoke(IPC.renameSymbol, folder, request),
  callHierarchy: (folder, request) => ipcRenderer.invoke(IPC.callHierarchy, folder, request),
  staleCallers: (folder) => ipcRenderer.invoke(IPC.staleCallers, folder),
  replaceInFiles: (folder, request) => ipcRenderer.invoke(IPC.replaceInFiles, folder, request),
  stageChange: (folder, request) => ipcRenderer.invoke(IPC.stageChange, folder, request),
  revertChange: (folder, request) => ipcRenderer.invoke(IPC.revertChange, folder, request),
  lineSessions: (folder, path) => ipcRenderer.invoke(IPC.lineSessions, folder, path),
  onAgentEdits: (listener) => subscribe<[import('../shared/codeNavExtras').AgentEditEvent]>(IPC.agentEdits, listener),
  editorConfig: (folder, path) => ipcRenderer.invoke(IPC.editorConfig, folder, path),
  fileLog: (folder, path) => ipcRenderer.invoke(IPC.filesLog, folder, path),
  fileCommitDetails: (folder, hash) => ipcRenderer.invoke(IPC.filesCommitDetails, folder, hash),
  fileCommitFile: (folder, hash, path, full) => ipcRenderer.invoke(IPC.filesCommitFile, folder, hash, path, full),
  filePreviewUrl: (folder, path, text) => ipcRenderer.invoke(IPC.filesPreviewUrl, folder, path, text),
  fileImage: (folder, path, base) => ipcRenderer.invoke(IPC.filesImage, folder, path, base),
  diagramStatus: () => ipcRenderer.invoke(IPC.diagramStatus),
  diagramDownload: () => ipcRenderer.invoke(IPC.diagramDownload),
  diagramRenderText: (text) => ipcRenderer.invoke(IPC.diagramRenderText, text),
  diagramRender: (folder, path, text, sourceLine) => ipcRenderer.invoke(IPC.diagramRender, folder, path, text, sourceLine),
  diagramCopy: (svg) => ipcRenderer.invoke(IPC.diagramCopy, svg),
  diagramSave: (name, svg, pngDataUrl) => ipcRenderer.invoke(IPC.diagramSave, name, svg, pngDataUrl),
  openFileInBrowser: (folder, path) => ipcRenderer.invoke(IPC.filesOpenBrowser, folder, path),
  linkedRepos: (projectId, folders) => ipcRenderer.invoke(IPC.filesLinked, projectId, folders),
  readInstruction: (folder, name) => ipcRenderer.invoke(IPC.instructionsRead, folder, name),
  writeInstruction: (request) => ipcRenderer.invoke(IPC.instructionsWrite, request),
  openInstruction: (folder, name) => ipcRenderer.invoke(IPC.instructionsOpen, folder, name),
  shellHistory: (projectId) => ipcRenderer.invoke(IPC.shellHistoryGet, projectId),
  addShellHistory: (projectId, command, cwd) => ipcRenderer.invoke(IPC.shellHistoryAdd, projectId, command, cwd),
  setTerminalProgress: (progress) => ipcRenderer.send(IPC.terminalProgress, progress),
  notify: (request) => ipcRenderer.send(IPC.notify, request),
  onNotifyClick: (listener) => subscribe<[string, import('../shared/notificationAction').NotificationAnswer?]>(IPC.notifyClick, listener),
  onLimitWarning: (listener) => subscribe<[string]>(IPC.limitWarning, listener),
  migrateLimitWarned: (legacy) => ipcRenderer.invoke(IPC.limitWarnedMigrate, legacy),
  setAttentionBadge: (count, waitingIds) => ipcRenderer.send(IPC.attentionBadge, count, waitingIds),
  onDesktopNewSession: (listener) => { ipcRenderer.on(IPC.desktopNewSession, () => listener()) },
  bridgePreview: () => ipcRenderer.invoke(IPC.bridgePreview),
  bridgeStatus: () => ipcRenderer.invoke(IPC.bridgeStatus),
  bridgeInstall: () => ipcRenderer.invoke(IPC.bridgeInstall),
  bridgeUninstall: () => ipcRenderer.invoke(IPC.bridgeUninstall),
  spawn: (request) => ipcRenderer.invoke(IPC.ptySpawn, request),
  write: (id, data) => ipcRenderer.send(IPC.ptyWrite, id, data),
  resize: (id, cols, rows) => ipcRenderer.send(IPC.ptyResize, id, cols, rows),
  kill: (id) => ipcRenderer.invoke(IPC.ptyKill, id),
  onData: (listener) => subscribe<[string, string]>(IPC.ptyData, listener),
  onExit: (listener) => subscribe<[string, number]>(IPC.ptyExit, listener),
  getTerminalSetup: (id) => ipcRenderer.invoke(IPC.ptySetupState, id),
  resolveTerminalSetup: (id, action) => ipcRenderer.invoke(IPC.ptySetupAction, id, action),
  onTerminalSetup: (listener) => subscribe<[string, import('../shared/terminalSetup').TerminalSetupState | null, number?]>(IPC.ptySetupChanged, listener),
  onRemoteSessionStarted: (listener) => subscribe<[RemoteSessionStarted]>(IPC.remoteSessionStarted, listener),
  listProcessActivity: (ids?: string[]) => ipcRenderer.invoke(IPC.processActivityList, ids),
  listDevPorts: () => ipcRenderer.invoke(IPC.devPortsList),
  serviceResources: (folder) => ipcRenderer.invoke(IPC.serviceResources, folder),
  serviceMetrics: (pids, containers) => ipcRenderer.invoke(IPC.serviceMetrics, pids, containers),
  db: {
    list: () => ipcRenderer.invoke(IPC.dbList),
    save: (input) => ipcRenderer.invoke(IPC.dbSave, input),
    test: (input) => ipcRenderer.invoke(IPC.dbTest, input),
    remove: (id) => ipcRenderer.invoke(IPC.dbRemove, id),
    discover: () => ipcRenderer.invoke(IPC.dbDiscover),
    databases: (id) => ipcRenderer.invoke(IPC.dbDatabases, id),
    schemas: (id, database) => ipcRenderer.invoke(IPC.dbSchemas, id, database),
    tables: (id, schema, filter, database) => ipcRenderer.invoke(IPC.dbTables, id, schema, filter, database),
    columns: (id, schema, table, database) => ipcRenderer.invoke(IPC.dbColumns, id, schema, table, database),
    preview: (id, schema, table, database) => ipcRenderer.invoke(IPC.dbPreview, id, schema, table, database),
    query: (id, sql, allowWrite, database) => ipcRenderer.invoke(IPC.dbQuery, id, sql, allowWrite, database),
    editInfo: (id, schema, table, database) => ipcRenderer.invoke(IPC.dbEditInfo, id, schema, table, database),
    apply: (id, schema, table, changes, database) => ipcRenderer.invoke(IPC.dbApply, id, schema, table, changes, database),
    cancel: () => ipcRenderer.invoke(IPC.dbCancel),
    history: (id) => ipcRenderer.invoke(IPC.dbHistory, id),
    clearHistory: (id) => ipcRenderer.invoke(IPC.dbClearHistory, id),
    // Databases power-ups: explain, saved queries, export to file
    explain: (id, sql, database) => ipcRenderer.invoke(IPC.dbExplain, id, sql, database),
    savedList: (id) => ipcRenderer.invoke(IPC.dbSavedList, id),
    savedSave: (id, name, sql, idToUpdate) => ipcRenderer.invoke(IPC.dbSavedSave, id, name, sql, idToUpdate),
    savedRemove: (id, queryId) => ipcRenderer.invoke(IPC.dbSavedRemove, id, queryId),
    exportFile: (suggestedName, format, text) => ipcRenderer.invoke(IPC.dbExportFile, suggestedName, format, text)
  },
  liveRequests: (pid, port, started) => ipcRenderer.invoke(IPC.liveRequests, pid, port, started),
  stopLiveRequests: () => ipcRenderer.invoke(IPC.stopLiveRequests),
  containerLog: (id) => ipcRenderer.invoke(IPC.containerLog, id),
  pickServiceLog: (pid, port) => ipcRenderer.invoke(IPC.pickServiceLog, pid, port),
  releaseServiceLog: (id) => ipcRenderer.invoke(IPC.releaseServiceLog, id),
  readServiceLog: (id) => ipcRenderer.invoke(IPC.readServiceLog, id),
  readServiceLogFrom: (id, offset) => ipcRenderer.invoke(IPC.readServiceLogFrom, id, offset),
  containerFollow: (id, cursor) => ipcRenderer.invoke(IPC.containerFollow, id, cursor),
  stopContainerFollow: () => ipcRenderer.invoke(IPC.stopContainerFollow),
  stopDevPort: (pid, port, startedAt) => ipcRenderer.invoke(IPC.devPortsStop, pid, port, startedAt),
  listSkills: () => ipcRenderer.invoke(IPC.skillsList),
  chatCommands: (request) => ipcRenderer.invoke(IPC.chatCommands, request),
  openSkill: (id) => ipcRenderer.invoke(IPC.skillsOpen, id),
  exportSkill: (id) => ipcRenderer.invoke(IPC.skillsExport, id),
  exportSkills: (ids) => ipcRenderer.invoke(IPC.skillsExportMany, ids),
  readClipboard: () => ipcRenderer.invoke(IPC.clipboardRead),
  writeClipboard: (text) => ipcRenderer.invoke(IPC.clipboardWrite, text),
  openExternal: (url) => ipcRenderer.invoke(IPC.openExternal, url),
  appInfo: () => ipcRenderer.invoke(IPC.appInfo),
  checkAgents: (force) => ipcRenderer.invoke(IPC.agentsCheck, force),
  onCliRun: (listener) => {
    ipcRenderer.on(IPC.cliRun, (_event, id: number, command) => {
      void listener(command).then((reply) => ipcRenderer.send(IPC.cliDone, id, reply))
    })
  },
  onCliNotice: (listener) => subscribe<[string, boolean]>(IPC.cliNotice, listener),
  cliReady: () => ipcRenderer.send(IPC.cliReady),
  reportSlow: (report) => ipcRenderer.send(IPC.slowReport, report),
  getUpdateState: () => ipcRenderer.invoke(IPC.updateGet),
  onUpdateState: (listener) => subscribe<[UpdateState]>(IPC.updateState, listener),
  checkForUpdate: () => ipcRenderer.invoke(IPC.updateCheck),
  downloadUpdate: () => ipcRenderer.invoke(IPC.updateDownload),
  retryUpdate: () => ipcRenderer.invoke(IPC.updateRetry),
  dismissUpdate: () => ipcRenderer.invoke(IPC.updateDismiss),
  restartToUpdate: () => ipcRenderer.invoke(IPC.updateRestart),
  openUpdateLink: (url) => ipcRenderer.invoke(IPC.updateOpenLink, url),
  usageReport: (range) => ipcRenderer.invoke(IPC.usageGet, range),
  workReport: (period, offset) => ipcRenderer.invoke(IPC.workGet, period, offset ?? 0),
  workRecap: () => ipcRenderer.invoke(IPC.workRecap),
  usageSnapshot: () => ipcRenderer.invoke(IPC.usageSnapshot),
  agentAccounts: (fresh?: boolean) => ipcRenderer.invoke(IPC.agentAccounts, fresh),
  knownLimits: () => ipcRenderer.invoke(IPC.knownLimits),
  exportTranscript: (request) => ipcRenderer.invoke(IPC.transcriptExport, request),
  writeHandoffTranscript: (request) => ipcRenderer.invoke(IPC.handoffTranscript, request),
  revealHandoff: (path) => ipcRenderer.invoke(IPC.handoffReveal, path),
  // Relay chat.
  writeRelayText: (request) => ipcRenderer.invoke(IPC.relayText, request),
  sessionTimeline: (request) => ipcRenderer.invoke(IPC.timelineSession, request),
  exportTimeline: (request) => ipcRenderer.invoke(IPC.timelineExport, request),
  searchTimelines: (request) => ipcRenderer.invoke(IPC.timelineSearch, request),
  compareProbe: (folder) => ipcRenderer.invoke(IPC.compareProbe, folder),
  compareCreate: (folder, short) => ipcRenderer.invoke(IPC.compareCreate, folder, short),
  compareStatus: (repo, path, branch) => ipcRenderer.invoke(IPC.compareStatus, repo, path, branch),
  worktreeCreate: (folder, short) => ipcRenderer.invoke(IPC.worktreeCreate, folder, short),
  worktreeSetupInspect: (folder) => ipcRenderer.invoke(IPC.worktreeSetupInspect, folder),
  worktreeSetupSave: (folder, patterns) => ipcRenderer.invoke(IPC.worktreeSetupSave, folder, patterns),
  compareRemove: (request) => ipcRenderer.invoke(IPC.compareRemove, request),
  runWorktreeCreate: (folder, short) => ipcRenderer.invoke(IPC.runWorktreeCreate, folder, short),
  mergeOverview: (request) => ipcRenderer.invoke(IPC.mergeOverview, request),
  mergeCommit: (request) => ipcRenderer.invoke(IPC.mergeCommit, request),
  mergeInto: (request) => ipcRenderer.invoke(IPC.mergeInto, request),
  mergeRemove: (request) => ipcRenderer.invoke(IPC.mergeRemove, request),
  worktreeCleanupList: (folder, openPaths, options) => ipcRenderer.invoke(IPC.worktreeCleanupList, folder, openPaths, options),
  worktreeCleanupCount: (folder, openPaths) => ipcRenderer.invoke(IPC.worktreeCleanupCount, folder, openPaths),
  worktreeCleanupRun: (request) => ipcRenderer.invoke(IPC.worktreeCleanupRun, request),
  usageExport: (request) => ipcRenderer.invoke(IPC.usageExport, request),
  usageExportReveal: (path) => ipcRenderer.invoke(IPC.usageExportReveal, path),
  listRecordings: () => ipcRenderer.invoke(IPC.recordingsList),
  readRecording: (id) => ipcRenderer.invoke(IPC.recordingsRead, id),
  recordingStats: () => ipcRenderer.invoke(IPC.recordingsStats),
  deleteAllRecordings: () => ipcRenderer.invoke(IPC.recordingsDeleteAll),
  openRecordingsFolder: () => ipcRenderer.invoke(IPC.recordingsOpenFolder),
  setRecordingPaused: (id, paused) => ipcRenderer.invoke(IPC.recordingsPause, id, paused),
  setRecordingTitle: (id, title) => ipcRenderer.send(IPC.recordingsTitle, id, title),
  onCloseCheck: (listener) => {
    ipcRenderer.on(IPC.closeCheck, () => {
      ipcRenderer.send(IPC.closeCheckAck)
      void listener().then((ok) => ipcRenderer.send(IPC.closeCheckDone, ok), () => ipcRenderer.send(IPC.closeCheckDone, true))
    })
  },
  onAway: (listener) => {
    ipcRenderer.on(AWAY_IPC.changed, (_event, change: unknown) => {
      if (isAwayChange(change)) listener(change)
    })
  },
  onFlushRequest: (listener) => {
    ipcRenderer.on(IPC.flushRequest, () => {
      void listener().finally(() => ipcRenderer.send(IPC.flushDone))
    })
  }
}

contextBridge.exposeInMainWorld('gridApi', api)
