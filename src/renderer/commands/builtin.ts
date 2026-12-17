import { AGENTS, AGENT_NAMES, agentOf } from '../../shared/agents'
import { newHttpRequest, openHttp, pasteCurlFromClipboard } from '../http/httpCommands'
import { bind, formatShortcut } from '../../shared/shortcuts'
import { FILE_ASK_SHORTCUT, fileHistoryShortcut } from '../../shared/filesShortcuts'
import {
  addTab,
  closePane,
  focusRelative,
  focusPaneAt,
  focusNextAttention,
  findInPane,
  movePane,
  movePaneBy,
  openChanges,
  openDetails,
  paneHasRepo,
  openPaneFolder,
  openQuickPick,
  openResumePicker,
  togglePinned,
  openWhatsNew,
  openOnboarding,
  openSettings,
  runUpdateAction,
  setDimOtherPanes,
  showPaneDiff,
  showView,
  startSession,
  toggleMaximize,
  toggleSidebar,
  setColorSessionsByTag,
  toggleThemePicker,
  focusPane,
  makeLarge,
  canMakeLargePane
} from '../actions'
import { derivePanes } from '../derive'
import { applyStashPane, fetchPane, pullPane, stashPane, switchBranchPane } from '../gitQuickActions'
import { openInstructionsForPane } from '../instructionsActions'
import {
  canJumpPrompt,
  clearScrollback,
  copyCurrentPrompt,
  copyLastReply,
  jumpPrompt
} from '../terminalActions'
import { exportTranscript } from '../transcriptActions'
import { replayPane } from '../replayActions'
import { openShortcutsSheet } from '../components/shortcutsSheet'
import { toggleQuickOpen } from '../components/quickOpen'
import { openGlobalSearch } from '../components/globalSearch'
import { filesTarget, openFolderInFiles, requestFilesCommand, type FilesCommand } from '../files/filesActions'
import { openTimelineWith, toggleTimeline } from '../timelineActions'
import { paneById, store, type AppState } from '../state'
import { setGridStyle, setSessionsLayout, showPanelTab, toggleDockedPanel } from '../sessionsLayout'
import { SIDEBAR_FILTER_EVENT } from '../../shared/sidebarModel'
import { registerCommands, registerProvider, type Command } from './registry'
import { editSpendLimit, pauseAllAgents } from '../spendActions'
import { toggleMiniWindow } from '../miniWindowSync'
import { accountsReport, addAccount, switchAccount } from '../accounts/accountsClient'
import { accountName } from '../../shared/accounts'
import { pickNextAccount } from '../../shared/accountRotation'
import { restoreEarlierLayout } from '../layoutSnapshotActions'

const hasPane = (state: AppState): boolean => paneById(state, state.focusedId) !== undefined

const withKeys = (text: string): Pick<Command, 'keys' | 'shortcut'> => ({
  keys: [bind(text)],
  shortcut: formatShortcut(bind(text))
})

const functionKey = (key: string, shift = false): Pick<Command, 'keys' | 'shortcut'> => {
  const binding = { key, ctrl: false, shift, alt: false }
  return { keys: [binding], shortcut: formatShortcut(binding) }
}

const filesOnly = (state: AppState): boolean => state.view === 'files'

function filesCommand(id: string, title: string, command: FilesCommand, keys: Pick<Command, 'keys' | 'shortcut'>, keywords: string): Command {
  return { id, title, group: 'Actions', keywords: `files code ${keywords}`, ...keys, enabled: filesOnly, run: () => requestFilesCommand(command) }
}

// Ctrl+Shift+T is the session timeline in the grid: in Files the same key must reach Go to Everything, so these keys win there.
const filesKey = (command: Command): Command => ({ ...command, keyWhen: () => store.state.view === 'files' })

const PANEL_OPEN_DELAY_MS = 150

// Panel tabs open from anywhere: outside Files the view opens on the focused session's project first.
function panelCommand(id: string, title: string, command: FilesCommand, keywords: string): Command {
  return {
    id, title, group: 'Actions', keywords: `files panel ${keywords}`,
    run: () => {
      if (store.state.view === 'files') return requestFilesCommand(command)
      const target = filesTarget()
      if (target) openFolderInFiles(target)
      else showView('files')
      window.setTimeout(() => requestFilesCommand(command), PANEL_OPEN_DELAY_MS)
    }
  }
}

// Code navigation keys work only while Files is showing, so Ctrl+Shift+O keeps filtering the sidebar in the grid.
function filesNavigationCommands(): Command[] {
  return [
    filesCommand('files.copyDiagram', 'Copy diagram as SVG', 'copy-diagram', {}, 'diagram plantuml mermaid export clipboard svg'),
    filesCommand('files.saveDiagram', 'Save diagram as…', 'save-diagram', {}, 'diagram plantuml mermaid export image png svg'),
    filesCommand('files.definition', 'Go to Definition', 'definition', functionKey('F12'), 'jump declaration f12'),
    filesCommand('files.implementation', 'Go to Implementation', 'implementation', withKeys('Ctrl+F12'), 'jump implements f12'),
    filesCommand('files.references', 'Find All References', 'references', functionKey('F12', true), 'usages peek f12'),
    filesCommand('files.back', 'Go Back', 'back', fileHistoryShortcut('back'), 'previous location history navigate'),
    filesCommand('files.forward', 'Go Forward', 'forward', fileHistoryShortcut('forward'), 'next location history navigate'),
    filesKey(filesCommand('files.goto', 'Go to Everything…', 'goto', withKeys('Ctrl+T'), 'search files types symbols commands camel ctrl t')),
    filesKey(filesCommand('files.gotoFiles', 'Go to File…', 'goto-files', withKeys('Ctrl+Shift+T'), 'search files open name path')),
    filesKey(filesCommand('files.gotoSymbols', 'Go to Symbol in Project…', 'goto-symbols', withKeys('Ctrl+Alt+Shift+T'), 'search types classes methods members workspace')),
    filesCommand('files.symbol', 'Go to Symbol in this file…', 'symbol', withKeys('Ctrl+Shift+O'), 'outline method class function'),
    filesCommand('files.line', 'Go to Line…', 'line', withKeys('Ctrl+G'), 'goto number position'),
    filesCommand('files.rename', 'Rename Symbol…', 'rename', functionKey('F2'), 'refactor name all files preview'),
    filesCommand('files.replace', 'Replace in Files…', 'replace', withKeys('Ctrl+Shift+H'), 'search replace across files preview'),
    filesCommand('files.calls', 'Call Hierarchy', 'calls', withKeys('Ctrl+Shift+Alt+H'), 'callers callees incoming outgoing'),
    filesCommand('files.nextProblem', 'Go to Next Problem', 'next-problem', functionKey('F8'), 'error warning marker underline'),
    filesCommand('files.previousProblem', 'Go to Previous Problem', 'previous-problem', functionKey('F8', true), 'error warning marker underline'),
    filesCommand('files.nextChange', 'Go to Next Change', 'next-change', functionKey('F7'), 'diff review hunk changes'),
    filesCommand('files.previousChange', 'Go to Previous Change', 'previous-change', functionKey('F7', true), 'diff review hunk changes'),
    filesCommand('files.ask', 'Ask an Agent About This Code…', 'ask', withKeys(FILE_ASK_SHORTCUT), 'send selection question symbol references'),
    filesCommand('files.stale', 'Show Callers the Agent Did Not Update', 'stale', {}, 'unupdated stale callers implementations changed'),
    filesCommand('files.follow', 'Follow the Agent', 'follow', {}, 'watch open edited files live toggle')
  ]
}

function focusedAction(id: string, title: string, run: (paneId: string) => unknown, keywords?: string): Command {
  return {
    id,
    title,
    group: 'Actions',
    keywords,
    enabled: hasPane,
    run: () => {
      const paneId = store.state.focusedId
      if (paneId) void run(paneId)
    }
  }
}

export function installBuiltinCommands(): void {
  registerCommands(
    { id: 'session.new', title: 'New session', group: 'Actions', ...withKeys('Ctrl+N'), run: () => openQuickPick() },
    {
      id: 'layout.restore-earlier', title: 'Restore an earlier layout', group: 'Actions',
      keywords: 'layout history snapshot restore recover', run: () => void restoreEarlierLayout()
    },
    {
      id: 'session.new-other',
      title: 'New session with the next agent',
      group: 'Actions',
      ...withKeys('Ctrl+Shift+N'),
      searchOnly: true,
      run: () => openQuickPick('other')
    },
    { id: 'session.resume', title: 'Resume a session', group: 'Actions', ...withKeys('Ctrl+Shift+R'), run: () => openResumePicker() },
    {
      id: 'pane.maximize',
      title: 'Maximize or restore the pane',
      group: 'Actions',
      ...withKeys('Ctrl+Enter'),
      scope: 'grid',
      enabled: hasPane,
      run: () => toggleMaximize()
    },
    {
      id: 'pane.next',
      title: 'Focus the next pane',
      group: 'Actions',
      keys: [bind('Ctrl+Tab'), bind('Ctrl+Alt+ArrowRight')],
      shortcut: formatShortcut(bind('Ctrl+Tab')),
      scope: 'grid',
      enabled: hasPane,
      run: () => focusRelative(1)
    },
    {
      id: 'pane.previous',
      title: 'Focus the previous pane',
      group: 'Actions',
      keys: [bind('Ctrl+Shift+Tab'), bind('Ctrl+Alt+ArrowLeft')],
      shortcut: formatShortcut(bind('Ctrl+Shift+Tab')),
      scope: 'grid',
      enabled: hasPane,
      run: () => focusRelative(-1)
    },
    {
      id: 'pane.next-attention',
      title: 'Jump to the next pane that needs you',
      group: 'Actions',
      keywords: 'waiting done permission attention next jump',
      ...withKeys('Ctrl+Shift+J'),
      enabled: (state) => Object.values(state.attention).some((a) => a !== 'none'),
      run: () => void focusNextAttention()
    },
    ...Array.from({ length: 9 }, (_, i): Command => ({
      id: `pane.focus-${i + 1}`,
      title: `Focus pane ${i + 1}`,
      group: 'Actions',
      ...withKeys(`Ctrl+${i + 1}`),
      scope: 'grid',
      searchOnly: true,
      enabled: (state) => state.panes.length > i,
      run: () => focusPaneAt(i)
    })),
    {
      id: 'pane.make-large',
      title: 'Make the pane large',
      group: 'Actions',
      keywords: 'big main focus spot calm promote',
      ...withKeys('Ctrl+Alt+L'),
      scope: 'grid',
      enabled: (state) => state.focusedId !== null && canMakeLargePane(state, state.focusedId),
      run: () => makeLarge()
    },
    {
      id: 'pane.pin',
      title: 'Pin or unpin the pane',
      group: 'Actions',
      keywords: 'keep visible side column sticky',
      scope: 'grid',
      enabled: hasPane,
      run: () => togglePinned()
    },
    {
      id: 'pane.move-earlier',
      title: 'Move the pane earlier',
      group: 'Actions',
      keywords: 'reorder left up arrange',
      ...withKeys('Ctrl+Shift+Alt+ArrowLeft'),
      scope: 'grid',
      enabled: hasPane,
      run: () => void (store.state.focusedId && movePaneBy(store.state.focusedId, -1))
    },
    {
      id: 'pane.move-later',
      title: 'Move the pane later',
      group: 'Actions',
      keywords: 'reorder right down arrange',
      ...withKeys('Ctrl+Shift+Alt+ArrowRight'),
      scope: 'grid',
      enabled: hasPane,
      run: () => void (store.state.focusedId && movePaneBy(store.state.focusedId, 1))
    },
    {
      id: 'pane.move-first',
      title: 'Move the pane to the first position',
      group: 'Actions',
      keywords: 'reorder arrange top',
      ...withKeys('Ctrl+Shift+Alt+Home'),
      scope: 'grid',
      searchOnly: true,
      enabled: hasPane,
      run: () => void (store.state.focusedId && movePane(store.state.focusedId, 0))
    },
    {
      id: 'pane.move-last',
      title: 'Move the pane to the last position',
      group: 'Actions',
      keywords: 'reorder arrange bottom',
      ...withKeys('Ctrl+Shift+Alt+End'),
      scope: 'grid',
      searchOnly: true,
      enabled: hasPane,
      run: () => void (store.state.focusedId && movePane(store.state.focusedId, store.state.panes.length - 1))
    },
    {
      ...focusedAction('pane.find', 'Find in the terminal (in Files: search files)', findInPane, 'search text output find in files'),
      ...withKeys('Ctrl+Shift+F')
    },
    {
      id: 'terminal.previous-prompt',
      title: 'Go to the previous prompt',
      group: 'Actions',
      keywords: 'jump scroll input history marker',
      ...withKeys('Ctrl+ArrowUp'),
      scope: 'grid',
      enabled: (state) => hasPane(state) && canJumpPrompt(-1),
      run: () => jumpPrompt(-1)
    },
    {
      id: 'terminal.next-prompt',
      title: 'Go to the next prompt',
      group: 'Actions',
      keywords: 'jump scroll input history marker',
      ...withKeys('Ctrl+ArrowDown'),
      scope: 'grid',
      enabled: (state) => hasPane(state) && canJumpPrompt(1),
      run: () => jumpPrompt(1)
    },
    {
      ...focusedAction('terminal.copy-reply', 'Copy the last reply', copyLastReply, 'clipboard answer output response'),
      ...withKeys('Ctrl+Alt+C')
    },
    {
      ...focusedAction('terminal.copy-prompt', 'Copy the prompt you are typing', copyCurrentPrompt, 'clipboard input draft current'),
      ...withKeys('Ctrl+Alt+P')
    },
    focusedAction('terminal.clear-scrollback', 'Clear the terminal scrollback', clearScrollback, 'history wipe screen output'),
    focusedAction('pane.instructions', 'Edit project instructions', openInstructionsForPane, 'claude agents md rules'),
    {
      id: 'agents.pause-all',
      title: 'Pause all working agents…',
      group: 'Actions',
      keywords: 'interrupt stop escape everything halt',
      ...withKeys('Ctrl+Shift+.'),
      run: () => void pauseAllAgents()
    },
    focusedAction('project.spend-limit', 'Set a spending limit for this project…', (id) => {
      const projectId = paneById(store.state, id)?.projectId
      if (projectId) void editSpendLimit(projectId)
    }, 'cost budget dollars money warn daily weekly'),
    focusedAction('pane.vscode', 'Open in VS Code', (id) => openPaneFolder(id, 'vscode'), 'editor folder'),
    focusedAction('pane.explorer', 'Open in Explorer', (id) => openPaneFolder(id, 'explorer'), 'folder files'),
    focusedAction('pane.terminal', 'Open a terminal here', (id) => addTab(id, 'shell'), 'shell tab'),
    focusedAction('pane.diff', 'Show git diff', showPaneDiff, 'changes'),
    focusedAction('git.pull', 'Pull', pullPane, 'git fast-forward update upstream'),
    focusedAction('git.switch', 'Switch branch…', switchBranchPane, 'git checkout create branch'),
    focusedAction('git.stash', 'Stash changes', stashPane, 'git save uncommitted work'),
    focusedAction('git.stash-pop', 'Apply last stash', applyStashPane, 'git pop restore'),
    focusedAction('git.fetch', 'Fetch', fetchPane, 'git prune remote ahead behind'),
    {
      id: 'pane.changes',
      title: 'Show changes and commit',
      group: 'Actions',
      keywords: 'git commit discard stage diff push',
      ...withKeys('Ctrl+Shift+G'),
      enabled: (state) => hasPane(state) && paneHasRepo(state.focusedId ?? ''),
      run: () => void (store.state.focusedId && openChanges(store.state.focusedId))
    },
    {
      ...focusedAction('pane.timeline', 'Show session timeline', toggleTimeline, 'history events edits commands tests approvals search insights'),
      ...withKeys('Ctrl+Shift+T')
    },
    {
      ...focusedAction('pane.inventory', 'Show what this chat used', (paneId) => showPanelTab(paneId, 'inventory'), 'inventory in this chat connectors mcp calls files read edited created skills todo to-do plan'),
      ...withKeys('Ctrl+Alt+I')
    },
    {
      ...focusedAction('timeline.search-all', 'Search all session timelines…', (id) => openTimelineWith(id, { scope: 'all' }), 'find prompts edits commands tests old closed past sessions history'),
      ...withKeys('Ctrl+Alt+F')
    },
    focusedAction('pane.replay', 'Replay the session', replayPane, 'play back terminal recording history'),
    focusedAction('pane.transcript', 'Export transcript…', exportTranscript, 'save markdown html conversation chat history'),
    focusedAction('pane.details', 'Show pane details', openDetails, 'context limits files'),
    focusedAction('pane.close', 'Close the pane', closePane, 'stop session'),
    { id: 'view.sidebar', title: 'Toggle the sidebar', group: 'Actions', run: () => toggleSidebar() },
    {
      id: 'sidebar.filter',
      title: 'Filter projects and sessions',
      group: 'Actions',
      keywords: 'sidebar search find projects',
      ...withKeys('Ctrl+Shift+O'),
      scope: 'grid',
      run: () => void window.dispatchEvent(new CustomEvent(SIDEBAR_FILTER_EVENT))
    },
    { id: 'view.toggleTagColors', title: 'Toggle tag colours', group: 'Actions', keywords: 'session tag bug feature colour color chip', run: () => setColorSessionsByTag(!store.state.settings.colorSessionsByTag) },
    { id: 'view.projects', title: 'Open Projects', group: 'Actions', keywords: 'folders', run: () => showView('projects') },
    { id: 'view.files', title: 'Open Files', group: 'Actions', keywords: 'files tree editor code browse project explorer', ...withKeys('Ctrl+Shift+E'), run: () => showView('files') },
    {
      id: 'files.inspector',
      title: 'Show or hide outline and activity',
      group: 'Actions',
      keywords: 'files inspector outline activity panel side right',
      ...withKeys('Ctrl+Alt+B'),
      enabled: (state) => state.view === 'files',
      run: () => requestFilesCommand('toggle-inspector')
    },
    {
      id: 'files.explorer',
      title: 'Show or hide the file explorer',
      group: 'Actions',
      keywords: 'files explorer tree sidebar left panel',
      ...withKeys('Ctrl+Alt+E'),
      enabled: (state) => state.view === 'files',
      run: () => requestFilesCommand('toggle-explorer')
    },
    panelCommand('files.config', 'Show config files', 'show-config', 'appsettings launchsettings env environment variables secrets settings'),
    panelCommand('files.pr', 'Show pull request', 'show-pr', 'github gh review comments ci checks merge create'),
    panelCommand('files.browser', 'Show browser', 'show-browser', 'preview localhost web page devtools screenshot'),
    {
      id: 'files.worktree',
      title: 'Switch worktree…',
      group: 'Actions',
      keywords: 'files checkout branch git worktree switch',
      ...withKeys('Ctrl+Alt+W'),
      enabled: (state) => state.view === 'files',
      run: () => requestFilesCommand('switch-worktree')
    },
    {
      id: 'files.branch',
      title: 'Switch branch…',
      group: 'Actions',
      keywords: 'files git branch switch checkout remote new',
      enabled: (state) => state.view === 'files',
      run: () => requestFilesCommand('switch-branch')
    },
    ...filesNavigationCommands(),
    {
      id: 'view.sessionSearch',
      title: 'Search all sessions',
      group: 'Actions',
      keywords: 'find past history prompts replies transcript timeline everywhere',
      ...withKeys('Ctrl+Shift+H'),
      enabled: (state) => state.view !== 'files',
      run: () => openGlobalSearch()
    },
    { id: 'view.quickopen', title: 'Find a file…', group: 'Actions', keywords: 'quick open ctrl p files search project fuzzy', ...withKeys('Ctrl+P'), run: () => toggleQuickOpen() },
    { id: 'view.agents', title: 'Open Agent tools', group: 'Actions', keywords: 'agents install update cli', run: () => showView('agents') },
    { id: 'view.missions', title: 'Open Missions', group: 'Actions', keywords: 'mission plan tasks workers review', run: () => showView('missions') },
    { id: 'view.skills', title: 'Open Skills', group: 'Actions', keywords: 'installed export copy agent', run: () => showView('skills') },
    { id: 'tools.jwt', title: 'JWT decoder', group: 'Actions', keywords: 'tools token bearer signature', run: () => store.patch({ view: 'tools', toolPage: 'jwt' }) },
    { id: 'tools.json', title: 'JSON tools', group: 'Actions', keywords: 'format compare diff minify', run: () => store.patch({ view: 'tools', toolPage: 'json' }) },
    { id: 'tools.encrypt', title: 'Encrypt and decrypt', group: 'Actions', keywords: 'tools encryption hash keys crypto', run: () => store.patch({ view: 'tools', toolPage: 'encrypt' }) },
    { id: 'tools.regex', title: 'Regex tester', group: 'Actions', keywords: 'tools regular expression pattern match replace', run: () => store.patch({ view: 'tools', toolPage: 'regex' }) },
    { id: 'tools.diff', title: 'Text diff', group: 'Actions', keywords: 'tools compare texts lines changes', run: () => store.patch({ view: 'tools', toolPage: 'diff' }) },
    { id: 'tools.converter', title: 'Dev converter', group: 'Actions', keywords: 'tools timestamp unix cron base64 url hex encode decode', run: () => store.patch({ view: 'tools', toolPage: 'converter' }) },
    { id: 'http.open', title: 'Open HTTP', group: 'Actions', keywords: 'http requests postman api collections environments', run: () => openHttp() },
    { id: 'http.new', title: 'New HTTP request', group: 'Actions', keywords: 'http request api send tab', run: () => newHttpRequest() },
    { id: 'http.curl', title: 'Paste curl', group: 'Actions', keywords: 'http curl import clipboard request', run: () => void pasteCurlFromClipboard() },
    { id: 'view.usage', title: 'Open Usage', group: 'Actions', keywords: 'tokens cost limits history', run: () => showView('usage') },
    {
      id: 'view.settings',
      title: 'Open Settings',
      group: 'Actions',
      keywords: 'preferences options shortcut notifications updates changelog about',
      shortcut: 'Ctrl+,',
      keys: [{ key: ',', ctrl: true, shift: false, alt: false }],
      run: () => openSettings()
    },
    {
      id: 'view.board',
      title: 'Switch to board view',
      group: 'Actions',
      keywords: 'kanban columns layout',
      ...withKeys('Ctrl+Shift+B'),
      enabled: (state) => state.settings.sessionsLayout !== 'board',
      run: () => setSessionsLayout('board')
    },
    {
      id: 'view.grid-layout',
      title: 'Switch to grid view',
      group: 'Actions',
      keywords: 'panes layout',
      ...withKeys('Ctrl+Shift+B'),
      enabled: (state) => state.settings.sessionsLayout !== 'grid',
      run: () => setSessionsLayout('grid')
    },
    {
      id: 'view.session-panel',
      title: 'Show or hide the session panel',
      group: 'Actions',
      keywords: 'context outputs files session panel side right dock',
      ...withKeys('Ctrl+Alt+B'),
      enabled: (state) => state.view === 'grid' && state.settings.appearance.frame === 'sidebar' && state.settings.sessionsLayout === 'grid',
      run: () => toggleDockedPanel()
    },
    {
      id: 'view.panel',
      title: 'Switch to side panel view',
      group: 'Actions',
      keywords: 'layout one session changes plan checks panel beside',
      enabled: (state) => state.settings.sessionsLayout !== 'panel',
      run: () => setSessionsLayout('panel')
    },
    { id: 'view.toggleDim', title: 'Toggle dimming of other sessions', group: 'Actions', keywords: 'dim others focus calm idle sessions', run: () => setDimOtherPanes(!store.state.settings.dimOtherPanes) },
    { id: 'view.gridFocus', title: 'Sessions grid: calm focus', group: 'Actions', keywords: 'grid layout focus one large pane siblings calm sessions', run: () => setGridStyle('focus') },
    { id: 'view.gridTiles', title: 'Sessions grid: mission control', group: 'Actions', keywords: 'grid layout tiles equal mission control sessions', run: () => setGridStyle('tiles') },
    { id: 'view.grid', title: 'Open Sessions', group: 'Actions', keywords: 'back to the grid terminals', ...withKeys('Ctrl+Shift+S'), run: () => showView('grid') },
    { id: 'view.work', title: 'Open Work', group: 'Actions', keywords: 'tickets today summary tasks', ...withKeys('Ctrl+Shift+W'), run: () => showView('work') },
    { id: 'view.home', title: 'Open Home', group: 'Actions', keywords: 'dashboard home brief today overview widgets todo', run: () => showView('home') },
    { id: 'view.brief', title: 'Open the Board', group: 'Actions', keywords: 'board reviews pull requests stories tasks work items sprint', run: () => showView('brief') },
    {
      id: 'app.shortcuts',
      title: 'Keyboard shortcuts',
      group: 'Actions',
      keywords: 'keys hotkeys help bindings cheat sheet',
      shortcut: 'Ctrl+/',
      keys: [{ key: '/', ctrl: true, shift: false, alt: false }],
      run: () => void openShortcutsSheet()
    },
    { id: 'app.theme', title: 'Choose a theme', group: 'Actions', keywords: 'colors background', run: () => toggleThemePicker(true) },
    { id: 'app.updates', title: 'Check for updates', group: 'Actions', run: () => runUpdateAction('check') },
    { id: 'app.whats-new', title: "Show what's new", group: 'Actions', searchOnly: true, run: () => openWhatsNew() },
    { id: 'app.setup', title: 'Open Getting started', group: 'Actions', searchOnly: true, run: () => openOnboarding() }
  )
  registerProvider(sessionCommands)
  registerProvider(projectCommands)
  registerProvider(accountCommands)
  // After the session commands, so New session stays first in the palette.
  registerCommands({ id: 'view.mini', title: 'Mini window', group: 'Actions', keywords: 'float always on top sessions', ...withKeys('Ctrl+Alt+M'), run: toggleMiniWindow })
}

/** One command per saved Claude account, plus next, add and manage. */
function accountCommands(state: AppState): Command[] {
  const report = accountsReport()
  if (!report?.available) return []
  const others = report.accounts.filter((account) => account.id !== report.activeId)
  const next = pickNextAccount({ accounts: report.accounts, activeId: report.activeId, settings: { ...state.settings.accounts, threshold: 101 }, now: Date.now() })
  return [
    ...others.map((account): Command => ({
      id: `account:${account.id}`,
      title: `Switch Claude account to ${accountName(account)}`,
      group: 'Actions',
      hint: account.label.trim() ? account.email : account.plan ?? undefined,
      mark: 'claude',
      searchOnly: true,
      keywords: `claude account login switch ${account.email} ${account.label}`,
      run: () => void switchAccount(account.id)
    })),
    ...(next ? [{ id: 'account.next', title: 'Switch to the next Claude account', group: 'Actions', hint: accountName(next), keywords: 'claude account rotate next login', searchOnly: true, run: () => void switchAccount(next.id) } satisfies Command] : []),
    { id: 'account.add', title: 'Add a Claude account', group: 'Actions', keywords: 'claude account login sign in save', searchOnly: true, run: () => void addAccount() },
    { id: 'account.manage', title: 'Manage Claude accounts', group: 'Actions', keywords: 'claude accounts settings switch login', searchOnly: true, run: () => openSettings('accounts') }
  ]
}

function sessionCommands(state: AppState): Command[] {
  return derivePanes(state).map((view) => ({
    id: `session:${view.pane.id}`,
    title: `${view.index + 1} · ${view.title}`,
    group: 'Sessions',
    hint: view.project?.name,
    mark: view.agent === 'shell' ? undefined : view.agent,
    run: () => focusPane(view.pane.id)
  }))
}

function projectCommands(state: AppState): Command[] {
  return state.settings.projects.flatMap((project) =>
    AGENTS.map((agent): Command => ({
      id: `project:${project.id}:${agent}`,
      title: `Start ${AGENT_NAMES[agent]} in ${project.name}`,
      group: 'Projects',
      mark: agent,
      keywords: agent === 'agy' ? 'agy antigravity gemini' : undefined,
      searchOnly: agent !== agentOf(project),
      run: () => void startSession(project.id, agent)
    }))
  )
}
