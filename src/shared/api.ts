import type { AreaApi } from './areaIpc'
import type { DbApi } from './dbApi'
import type { AgentAccounts } from './agentAccounts'
import type { SlowReport } from './slowLog'
import type { KnownLimits } from './agentLimits'
import type { WorkPeriod, WorkReport } from './workDashboard'
import type { WorkRecapData } from './workRecap'
import type { ClipboardContent } from './clipboard'
import type { AgentsReport } from './agentTools'
import type { CliCommand, CliReply } from './cli'
import type { FileRef } from './filePaths'
import type { InstructionRead, InstructionWriteRequest, InstructionWriteResult } from './instructions'
import type { WorktreeStatus } from './compare'
import type { SessionWorktreeResult, MergeBackRequest, MergeOverviewResult, MergeResult, WorktreeCommitRequest, WorktreeRemoveRequest } from './mergeBack'
import type { BranchListResult, DirtyReportResult, GitQuickRequest, GitQuickResult, SyncCounts } from './gitBranches'
import type { IgnoreAddRequest, IgnoreAddResult, UntrackedFoldersResult } from './gitIgnore'
import type { ProjectGroup } from './worktreeGroups'
import type {
  CommitRequest,
  DiscardRequest,
  GitCommitResult,
  GitDiffResult,
  FileAgainstBaseResult,
  ProjectFileResult,
  ProjectFileWriteResult,
  ProjectFilesResult,
  RepoStatusResult,
  SessionBaseline,
  SessionBaselineResult,
  SessionStatusResult
} from './gitStatus'
import type { OpsSnapshot } from './opsFeed'
import type { RecordingStats, RecordingSummary } from './recordings'
import type { ProcessActivity } from './processActivity'
import type { BulkSkillExport, SkillEntry } from './skills'
import type { CrewSourceFile } from './crewSources'
import type { SettingsExportResult, SettingsImportRead } from './settingsTransfer'
import type { UpdateState } from './updates'
import type { UsageSnapshot } from './sessionCost'
import type { TimelineExportRequest, TimelineExportResult, TimelineRequest, TimelineResult } from './timeline'
import type { TimelineSearchRequest, TimelineSearchResult } from './timelineSearch'
import type { TranscriptRequest, TranscriptResult } from './transcript'
import type { HandoffTranscriptRequest, HandoffTranscriptResult } from './handoff'
import type { UsageRange, UsageReport } from './usage'
import type { CleanupListOptions, CleanupListResult, CleanupRequest, CleanupResult } from './worktreeCleanup'
import type { WorktreeSetupInspectResult } from './worktreeSetup'
import type { ExportGrouping, ExportRange, UsageExportResult } from './usageCsv'
import type {
  AgentKind,
  AppInfo,
  BridgePreview,
  BridgeResult,
  BridgeStatus,
  CodexSession,
  FolderCheck,
  GitChanges,
  GitResult,
  NotifyRequest,
  QuickOpenKind,
  RepoProbe,
  ResumeEntry,
  ResumeQuery,
  ResumeSession,
  StatusInfo,
  SessionFile,
  Settings,
  SettingsLoadResult,
  RemoteAccessPatch,
  RemoteAccessState,
  RemoteSessionStarted,
  SpawnRequest,
  SpawnResult,
  WorktreeRemoval,
  WorktreeResult,
  WorktreesResult
} from './types'

export interface GridApi extends AreaApi {
  devops: import('./devops').DevopsApi
  cryptoTool: import('./cryptoTool').CryptoToolApi
  http: import('./http/api').HttpApi
  shellHistory(projectId: string): Promise<import('./shellCommands').ShellHistoryEntry[]>
  addShellHistory(projectId: string, command: string, cwd: string): Promise<void>
  setTerminalProgress(progress: import('./terminalOsc').TerminalProgress | null): void
  getLoginItem(): Promise<import('./desktopSettings').LoginItemState>
  setLoginItem(enabled: boolean): Promise<import('./desktopSettings').LoginItemState>
  quit(): void
  miniWindow: import('./miniWindow').MiniHostApi
  todoFeed: import('./todoFeed').TodoFeedApi
  runs: import('./runCommands').RunApi
  tools: import('./filesTools').FilesToolsApi
  prWatch: import('./prWatch').PrWatchApi
  appTools: import('./appTools').AppToolsApi
  turn: import('./turnApi').TurnApi
  mcp: import('./mcp').McpApi
  agentFeatures: import('./agentFeatures').AgentFeaturesApi
  missions: import('./missions').MissionsApi
  accounts: import('./accounts').AccountsApi
  chat: import('./chatLog').ChatApi
  /** What a session used: its to-do list, connectors, files and skills. */
  inventory: import('./chatInventory').InventoryApi
  getSettings(): Promise<SettingsLoadResult>
  listLayoutSnapshots(): Promise<import('./layoutSnapshots').LayoutSnapshot[]>
  agentSkillStatus(): Promise<import('./agentSkill').SkillStatus>
  agentSkillInstall(): Promise<import('./agentSkill').SkillChange>
  agentSkillRemove(): Promise<import('./agentSkill').SkillChange>
  onAgentControlLog(listener: (message: string, kind: 'info' | 'error') => void): () => void
  agentRulesInfo(): Promise<import('./agentRules/types').AgentRulesInfo>
  /** Opens agent-rules.json in the editor, creating a commented template first when it is missing. Resolves to an error message or null. */
  openAgentRules(): Promise<string | null>
  reloadAgentRules(): Promise<{ info: import('./agentRules/types').AgentRulesInfo; rules: readonly import('./agentRules/types').AgentRule[] }>
  updateSettings(patch: Partial<Settings>): Promise<Settings>
  exportSettings(): Promise<SettingsExportResult>
  readSettingsImport(): Promise<SettingsImportRead>
  remoteAccess?: {
    getState(): Promise<RemoteAccessState>
    enable(): Promise<RemoteAccessState>
    disable(): Promise<RemoteAccessState>
    verify(): Promise<RemoteAccessState>
    refreshPairing(): Promise<RemoteAccessState>
    setPermissions(patch: RemoteAccessPatch): Promise<RemoteAccessState>
    reconnect(): Promise<RemoteAccessState>
    setAllowedEmail(email: string): Promise<RemoteAccessState>
    revokeDevice(id: string): Promise<RemoteAccessState>
    recordApproval(terminalId: string, allowed: boolean, tail?: string): Promise<void>
  }
  remoteCrew?: {
    publish(snapshot: import('./remoteCrew').RemoteCrewSnapshot): void
    onRun(listener: (id: string, request: { memberId: string; projectId: string; choice: string; fields: Record<string, string>; deadline: number }) => void): () => void
    reply(id: string, result: { ok: true; runId: string } | { ok: false; error: string }): void
  }
  pickFolder(): Promise<string | null>
  pickImage(): Promise<string | null>
  pickProjectIcon(): Promise<{ ok: true; path: string } | { ok: false; error: string } | null>
  detectedProjectIcon(folder: string): Promise<string | null>
  pathForFile(file: File): string
  checkFolder(path: string): Promise<FolderCheck>
  gitBranch(folder: string): Promise<string | null>
  projectGroups(): Promise<Record<string, ProjectGroup>>
  listSessions(): Promise<SessionFile[]>
  onSessions(listener: (sessions: SessionFile[]) => void): () => void
  listCodexSessions(): Promise<CodexSession[]>
  onCodexSessions(listener: (sessions: CodexSession[]) => void): () => void
  listStatus(): Promise<StatusInfo[]>
  onStatus(listener: (infos: StatusInfo[]) => void): () => void
  listOps(): Promise<OpsSnapshot[]>
  onOps(listener: (snapshots: OpsSnapshot[]) => void): () => void
  trackOps(sessionIds: string[]): void
  gitChanges(folder: string): Promise<GitChanges | null>
  gitFiles(folder: string): Promise<string[] | null>
  gitStatus(folder: string): Promise<RepoStatusResult>
  gitCommit(request: CommitRequest): Promise<GitCommitResult>
  gitPush(folder: string): Promise<GitResult>
  gitDiscard(request: DiscardRequest): Promise<GitResult>
  gitDiff(folder: string, path: string): Promise<GitDiffResult>
  gitDiffSince(folder: string, path: string, baseline: SessionBaseline): Promise<GitDiffResult>
  gitBaseline(folder: string): Promise<SessionBaselineResult>
  gitSessionStatus(folder: string, baseline: SessionBaseline): Promise<SessionStatusResult>
  checkpointPrepare(folder: string, sessionId: string): Promise<boolean>
  listCheckpoints(folder: string, sessionId: string, messageIds: string[]): Promise<Record<string, string>>
  rewindInfo(folder: string, sessionId: string, ref: string, files: Array<{ path: string; touchedAt?: number }>): Promise<{ ok: true; files: import('./rewind').RewindFileInfo[] } | { ok: false; error: string }>
  checkpointToWorktree(folder: string, sessionId: string, ref: string, worktree: string): Promise<{ ok: true; files: number } | { ok: false; error: string }>
  restoreCheckpoint(folder: string, sessionId: string, ref: string, paths: string[]): Promise<{ ok: true; beforeUndo: string | null; skipped: string[] } | { ok: false; error: string }>
  projectFiles(folder: string): Promise<ProjectFilesResult>
  projectFile(folder: string, path: string): Promise<ProjectFileResult>
  writeProjectFile(folder: string, path: string, text: string, expectedMtime: number): Promise<ProjectFileWriteResult>
  fileAgainstBase(folder: string, path: string): Promise<FileAgainstBaseResult>
  watchFiles(folder: string): Promise<void>
  unwatchFiles(folder: string): Promise<void>
  // folder is normalizeFolder(project folder); compare with normalizeFolder() on the renderer side. An empty paths list means refresh everything.
  /** The watcher of a folder stopped (key is normalizeFolder of it); the view says live updates are off. */
  onFilesWatchFailed(listener: (folder: string) => void): () => void
  onFilesChanged(listener: (folder: string, paths: string[]) => void): () => void
  gitSync(folder: string): Promise<SyncCounts | null>
  gitBranches(folder: string): Promise<BranchListResult>
  gitQuick(request: GitQuickRequest): Promise<GitQuickResult>
  /** Tracked changes and new files (with their size) in a folder, for the stash guard. */
  gitDirty(folder: string): Promise<DirtyReportResult>
  /** Folders whose files are all new, with their size, so Changes can fold them. */
  gitUntrackedFolders(folder: string): Promise<UntrackedFoldersResult>
  /** Adds one folder to the repository's root .gitignore. */
  gitIgnoreAdd(request: IgnoreAddRequest): Promise<IgnoreAddResult>
  listResumable(agent: AgentKind, folder: string): Promise<ResumeEntry[]>
  chatCommands(request: { agent: AgentKind; folder: string }): Promise<import('./chatComplete').CompletionItem[]>
  listAllResumable(query: ResumeQuery): Promise<ResumeSession[]>
  quickOpen(kind: QuickOpenKind, folder: string): Promise<void>
  findSolution(folder: string): Promise<string | null>
  existingFiles(folder: string, candidates: string[]): Promise<(string | null)[]>
  openFile(folder: string, ref: FileRef): Promise<void>
  openFileInVsCode(folder: string, path: string, line?: number): Promise<void>
  revealProjectPath(folder: string, path: string): Promise<{ ok: true } | { ok: false; error: string }>
  filesWorkspaces(projectId: string, folder?: string): Promise<import('./filesWorkspace').FilesWorkspacesResult>
  trashProjectPath(folder: string, path: string): Promise<import('./filesWorkspace').FilesTrashResult>
  searchFiles(folder: string, request: import('./fileSearch').SearchRequest): Promise<import('./fileSearch').SearchResult>
  codeNav(folder: string, request: import('./codeNav').CodeNavRequest): Promise<import('./codeNav').CodeNavResult>
  codeNavStatus(folder: string, path: string): Promise<import('./codeNav').CodeNavStatus>
  codeNavRestart(folder: string, path: string): Promise<void>
  codeNavInstall(): Promise<{ ok: true } | { ok: false; error: string }>
  hover(folder: string, request: import('./codeNavExtras').SymbolRequest): Promise<import('./codeNavExtras').HoverResult>
  renameSymbol(folder: string, request: import('./codeNavExtras').RenameSymbolRequest): Promise<import('./codeNavExtras').EditResult>
  callHierarchy(folder: string, request: import('./codeNavExtras').CallHierarchyRequest): Promise<import('./codeNavExtras').CallHierarchyResult>
  staleCallers(folder: string): Promise<import('./codeNavExtras').StaleCallersResult>
  replaceInFiles(folder: string, request: import('./codeNavExtras').ReplaceInFilesRequest): Promise<import('./codeNavExtras').EditResult>
  stageChange(folder: string, request: import('./codeNavExtras').HunkRequest): Promise<import('./codeNavExtras').HunkResult>
  revertChange(folder: string, request: import('./codeNavExtras').HunkRequest): Promise<import('./codeNavExtras').HunkResult>
  lineSessions(folder: string, path: string): Promise<import('./codeNavExtras').LineSessionsResult>
  onAgentEdits(listener: (event: import('./codeNavExtras').AgentEditEvent) => void): () => void
  editorConfig(folder: string, path: string): Promise<import('./codeNav').EditorConfigRules>
  fileLog(folder: string, path: string): Promise<import('./filePreview').FileLogResult>
  fileCommitDetails(folder: string, hash: string): Promise<import('./commitDetails').CommitDetailsResult>
  fileCommitFile(folder: string, hash: string, path: string, full?: boolean): Promise<import('./commitDetails').CommitFileResult>
  filePreviewUrl(folder: string, path: string, text: string | null): Promise<{ ok: true; url: string } | { ok: false; error: string }>
  fileImage(folder: string, path: string, base: boolean): Promise<import('./filePreview').FileImageResult>
  diagramStatus(): Promise<import('./diagrams').DiagramStatus>
  diagramDownload(): Promise<{ ok: true } | { ok: false; error: string }>
  diagramRenderText(text: string): Promise<import('./diagrams').DiagramResult>
  diagramRender(folder: string, path: string, text: string, sourceLine?: number): Promise<import('./diagrams').DiagramResult>
  diagramCopy(svg: string): Promise<{ ok: true } | { ok: false; error: string }>
  diagramSave(name: string, svg: string, pngDataUrl?: string): Promise<{ ok: true } | { ok: false; error: string }>
  openFileInBrowser(folder: string, path: string): Promise<{ ok: true } | { ok: false; error: string }>
  linkedRepos(projectId: string, folders: string[]): Promise<import('./linkedRepos').LinkedRepo[]>
  readInstruction(folder: string, name: string): Promise<InstructionRead>
  writeInstruction(request: InstructionWriteRequest): Promise<InstructionWriteResult>
  openInstruction(folder: string, name: string): Promise<void>
  notify(request: NotifyRequest): void
  onNotifyClick(listener: (paneId: string, answer?: import('./notificationAction').NotificationAnswer) => void): () => void
  onLimitWarning(listener: (message: string) => void): () => void
  migrateLimitWarned(legacy: unknown): Promise<void>
  setAttentionBadge(count: number, waitingIds?: string[]): void
  onDesktopNewSession(listener: () => void): void
  bridgePreview(): Promise<BridgePreview>
  bridgeStatus(): Promise<BridgeStatus>
  bridgeInstall(): Promise<BridgeResult>
  bridgeUninstall(): Promise<BridgeResult>
  spawn(request: SpawnRequest): Promise<SpawnResult>
  write(id: string, data: string): void
  resize(id: string, cols: number, rows: number): void
  kill(id: string): Promise<void>
  onData(listener: (id: string, data: string) => void): () => void
  onExit(listener: (id: string, exitCode: number) => void): () => void
  getTerminalSetup(id: string): Promise<import('./terminalSetup').TerminalSetupState | null>
  resolveTerminalSetup(id: string, action: import('./terminalSetup').TerminalSetupAction): Promise<SpawnResult>
  onTerminalSetup(listener: (id: string, state: import('./terminalSetup').TerminalSetupState | null, pid?: number) => void): () => void
  onRemoteSessionStarted(listener: (session: RemoteSessionStarted) => void): () => void
  listProcessActivity(visibleTabIds?: string[]): Promise<ProcessActivity[]>
  /** The listening TCP ports with their processes and owning sessions; read on demand, so ask only while they are on screen. */
  listDevPorts(): Promise<import('./devPorts').DevPortsResult>
  serviceResources(folder: string): Promise<import('./serviceResources').ServiceResources>
  /** Live CPU and memory for the given PIDs and containers; each call keeps the sampler alive for a few seconds. */
  serviceMetrics(pids: number[], containers: string[]): Promise<import('./processSample').LiveSnapshot>
  db: DbApi
  liveRequests(pid: number, port: number, started: number): Promise<{ active: boolean; closed: boolean; output: string }>
  stopLiveRequests(): Promise<void>
  containerLog(id: string): Promise<{ output: string; error?: string }>
  pickServiceLog(pid?: number, port?: number): Promise<{ id: string; name: string } | null>
  releaseServiceLog(id: string): Promise<void>
  readServiceLog(id: string): Promise<{ output: string; error?: string }>
  /** Only the bytes appended since `offset`; `reset` means the output replaces what the pane has. */
  readServiceLogFrom(id: string, offset: number | null): Promise<{ output: string; offset: number; reset: boolean; error?: string }>
  /** New lines of a container's streaming logs since `cursor`; the stream stops when the pane stops asking. */
  containerFollow(id: string, cursor: number | null): Promise<{ output: string; cursor: number; closed: boolean; error?: string }>
  stopContainerFollow(): Promise<void>
  /** Stops the process holding a port after a fresh scan still lists it; main refuses anything else. */
  stopDevPort(pid: number, port: number, startedAt: number | null): Promise<import('./devPorts').StopPortResult>
  listSkills(): Promise<SkillEntry[]>
  openSkill(id: string): Promise<void>
  exportSkill(id: string): Promise<string | null>
  /** Asks for a folder once, then exports every id. Null when the folder picker is cancelled. */
  exportSkills(ids: string[]): Promise<BulkSkillExport | null>
  /** Agent files, skills and Codex prompts on this PC, read-only. With ids, only those. */
  crewSources(ids?: string[]): Promise<CrewSourceFile[]>
  /** The current text of a linked agent, skill or prompt file, or null when it is gone. */
  crewReadLinked(path: string): Promise<string | null>
  readClipboard(): Promise<ClipboardContent>
  writeClipboard(text: string): Promise<void>
  openExternal(url: string): Promise<void>
  appInfo(): Promise<AppInfo>
  checkAgents(force: boolean): Promise<AgentsReport>
  onCliRun(listener: (command: CliCommand) => Promise<CliReply>): void
  onCliNotice(listener: (text: string, ok: boolean) => void): () => void
  cliReady(): void
  reportSlow(report: SlowReport): void
  getUpdateState(): Promise<UpdateState>
  onUpdateState(listener: (state: UpdateState) => void): () => void
  checkForUpdate(): Promise<void>
  downloadUpdate(): Promise<void>
  retryUpdate(): Promise<void>
  dismissUpdate(): Promise<void>
  restartToUpdate(): Promise<void>
  openUpdateLink(url: string): Promise<void>
  usageReport(range: UsageRange): Promise<UsageReport>
  usageSnapshot(): Promise<UsageSnapshot>
  agentAccounts(fresh?: boolean): Promise<AgentAccounts>
  knownLimits(): Promise<KnownLimits>
  /** `offset`: periods back from now (0 now, -1 the one before). */
  workReport(period: WorkPeriod, offset?: number): Promise<WorkReport>
  workRecap(): Promise<WorkRecapData>
  exportTranscript(request: TranscriptRequest): Promise<TranscriptResult>
  writeHandoffTranscript(request: HandoffTranscriptRequest): Promise<HandoffTranscriptResult>
  revealHandoff(path: string): Promise<void>
  sessionTimeline(request: TimelineRequest): Promise<TimelineResult>
  exportTimeline(request: TimelineExportRequest): Promise<TimelineExportResult>
  searchTimelines(request: TimelineSearchRequest): Promise<TimelineSearchResult>
  compareProbe(folder: string): Promise<RepoProbe>
  compareCreate(folder: string, short: string): Promise<WorktreesResult>
  compareStatus(repo: string, path: string, branch: string): Promise<WorktreeStatus>
  runWorktreeCreate(folder: string, short: string): Promise<WorktreeResult>
  compareRemove(request: WorktreeRemoval): Promise<GitResult>
  worktreeCreate(folder: string, short: string): Promise<SessionWorktreeResult>
  worktreeSetupInspect(folder: string): Promise<WorktreeSetupInspectResult>
  worktreeSetupSave(folder: string, patterns: string): Promise<GitResult>
  mergeOverview(request: MergeBackRequest): Promise<MergeOverviewResult>
  mergeCommit(request: WorktreeCommitRequest): Promise<GitCommitResult>
  mergeInto(request: MergeBackRequest): Promise<MergeResult>
  mergeRemove(request: WorktreeRemoveRequest): Promise<GitResult>
  worktreeCleanupList(folder: string, openPaths: string[], options?: Partial<CleanupListOptions>): Promise<CleanupListResult>
  worktreeCleanupCount(folder: string, openPaths: string[]): Promise<number>
  worktreeCleanupRun(request: CleanupRequest): Promise<CleanupResult>
  usageExport(request: { range: ExportRange; grouping: ExportGrouping }): Promise<UsageExportResult>
  usageExportReveal(path: string): Promise<boolean>
  listRecordings(): Promise<RecordingSummary[]>
  readRecording(id: string): Promise<string>
  recordingStats(): Promise<RecordingStats>
  deleteAllRecordings(): Promise<number>
  openRecordingsFolder(): Promise<void>
  setRecordingTitle(id: string, title: string): void
  /** Pass null to read the state. Resolves to null when the terminal is not being recorded. */
  setRecordingPaused(id: string, paused: boolean | null): Promise<boolean | null>
  onFlushRequest(listener: () => Promise<void>): void
  /** The owner left the computer or came back: window unfocused, screen locked, asleep or idle. */
  onAway(listener: (change: import('./away').AwayChange) => void): void
  /** Asked when the window is closing; resolve false to keep it open. */
  onCloseCheck(listener: () => Promise<boolean>): void
}
