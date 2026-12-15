import { tabMenu, type FileMenuEntry } from '../../shared/fileMenus'
import { toProjectPath } from '../../shared/projectPaths'
import { AGENT_NAMES } from '../../shared/agents'
import { attachmentOf, messageWithAttachments } from '../../shared/chatAttach'
import { api } from '../api'
import { startSessionIn } from '../actions'
import { derivePanes } from '../derive'
import { primaryTab, sendChatMessage } from '../chat/chatActions'
import { projectById, store } from '../state'
import { paneTerminal } from '../terminalActions'
import { lastOutputAt } from '../ptyActivity'
import { waitForSessionOutput, waitUntil } from './sessionWait'
import { insertIntoSession, promptReference, type FilesTarget } from './filesActions'
import { Explorer } from './explorer'
import { locationEntries, sendEntries } from './locationMenu'
import type { TreeTarget } from './filesTree'
import { treeActionContext } from './treeActionContext'
import { treeActionsFor } from './treeActionRegistry'
import { openContextMenu, type ContextEntry } from '../components/contextMenu'
import { openBranchSwitcher } from './branchSwitcher'
import { toast } from '../components/toast'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'
import { baseName, wait } from './filesUtil'

const SESSION_START_WAIT_MS = 15_000
const SESSION_SETTLE_MS = 3000
const SESSION_QUIET_MS = 600
const MENU_WAIT_MS = 150

export class FilesMenus {

  constructor(private readonly ctx: FilesContext) {}

  private get m(): FilesModel {
    return this.ctx.m
  }

  openLocationMenu(button: HTMLElement, worktreesFirst = false): void {
    void this.showLocationMenu(button, worktreesFirst)
  }

  locationMenu(button: HTMLElement, worktreesFirst: boolean, worktrees: 'loading' | 'failed' | 'ready'): HTMLElement | null {
    const target = this.m.target
    if (!target) return null
    const project = projectById(store.state, target.projectId)
    const box = button.getBoundingClientRect()
    const menu = openContextMenu({
      x: box.left, y: box.bottom + 2, label: 'Project and worktree', returnFocus: () => button.focus(), onClose: () => this.ctx.explorer.setLocationOpen(false),
      entries: locationEntries({
        projects: store.state.settings.projects, projectId: this.m.pending?.projectId ?? target.projectId, projectName: project?.name ?? 'this project', folder: this.m.pending?.folder ?? target.folder, checkouts: this.m.checkouts, linked: this.m.linked,
        git: this.m.isGit, worktrees, worktreesFirst,
        retryWorktrees: () => void this.showLocationMenu(button, worktreesFirst),
        switchProject: (id) => this.ctx.shell.switchProject(id),
        switchCheckout: (folder) => this.ctx.shell.switchCheckout(folder),
        openLinked: (repo) => this.ctx.shell.openLinked(repo),
        copyPath: () => void this.ctx.actions.copyText(target.folder, 'Path copied'),
        reveal: () => void api.quickOpen('explorer', target.folder)
      })
    })
    this.ctx.explorer.setLocationOpen(true, button)
    return menu
  }

  // The worktree list is read again every time the menu opens, so one added or removed outside Dawsha shows up.
  async showLocationMenu(button: HTMLElement, worktreesFirst: boolean): Promise<void> {
    if (!this.m.target) return
    const pending = this.ctx.shell.refreshCheckouts()
    const early = await Promise.race([pending, wait(MENU_WAIT_MS).then(() => 'pending' as const)])
    if (!this.m.target) return
    const menu = this.locationMenu(button, worktreesFirst, early === 'pending' ? 'loading' : early === 'failed' ? 'failed' : 'ready')
    if (early !== 'pending' || !menu) return
    const late = await pending
    if (!menu.isConnected || menu.classList.contains('leaving') || !this.m.target) return
    this.locationMenu(button, worktreesFirst, late === 'failed' ? 'failed' : 'ready')
  }

  async showBranchMenu(anchor: HTMLElement): Promise<void> {
    const target = this.m.target
    if (!target || !this.m.isGit) {
      toast('This folder is not a git repository.')
      return
    }
    await openBranchSwitcher({
      folder: target.folder, anchor,
      open: (open) => this.ctx.explorer.setLocationOpen(open, open ? anchor : null),
      switched: () => void this.afterBranchSwitch(target)
    })
  }

  async afterBranchSwitch(target: FilesTarget): Promise<void> {
    if (this.m.target !== target || !this.m.visible) return
    void this.ctx.shell.refreshCheckouts()
    await this.ctx.tree.loadTree()
    this.ctx.tabs.checkOpenDocs()
    void this.ctx.inspector.loadCommits()
    void this.ctx.inspector.refreshTouches()
  }

  liveSessions(): Array<{ paneId: string; title: string; agent: string }> {
    const projectId = this.m.target?.projectId
    if (!projectId) return []
    return derivePanes(store.state)
      .filter((view) => view.pane.projectId === projectId && view.agent !== 'shell' && !view.activeExited && paneTerminal(view.pane.id) !== undefined)
      .map((view) => ({ paneId: view.pane.id, title: view.title, agent: AGENT_NAMES[view.agent] }))
  }

  openSendMenu(anchor: HTMLElement): void {
    const doc = this.m.active()
    const set = this.m.set
    if (!doc || !set) return
    const cursor = doc.editor?.cursor()
    const range = cursor && cursor.selected > 0 ? { start: cursor.startLine, end: cursor.endLine } : undefined
    const reference = promptReference(toProjectPath(set.prefix, doc.path), range)
    const box = anchor.getBoundingClientRect()
    openContextMenu({
      x: box.left, y: box.bottom + 2, label: 'Send to agent', returnFocus: anchor, onClose: () => this.ctx.bar.setMenuOpen('send', false),
      entries: sendEntries({
        sessions: this.liveSessions(),
        sendTo: (paneId) => void insertIntoSession(paneId, reference),
        newSession: () => void this.newSessionWith(reference),
        copyMention: () => void this.ctx.actions.copyText(reference.trim(), '@mention copied')
      })
    })
    this.ctx.bar.setMenuOpen('send', true)
  }

  async newSessionWith(reference: string): Promise<void> {
    const target = this.m.target
    if (!target?.projectId) return
    toast('Starting a session…', 'info')
    const paneId = await startSessionIn(target.projectId, target.folder)
    if (!paneId) return
    const tabId = (): string | undefined => store.state.panes.find((pane) => pane.id === paneId)?.activeTabId
    const options = { timeoutMs: SESSION_START_WAIT_MS, stepMs: 200, sleep: wait }
    await waitUntil(() => paneTerminal(paneId) !== undefined, options)
    await waitForSessionOutput(() => lastOutputAt(tabId() ?? ''), Date.now, options, SESSION_QUIET_MS, SESSION_SETTLE_MS)
    insertIntoSession(paneId, reference)
  }

  openMoreMenu(anchor: HTMLElement): void {
    const doc = this.m.active()
    const set = this.m.set
    if (!doc || !set) return
    const entries: ContextEntry[] = [
      { label: 'Edit', keys: 'E', disabled: !doc.canEdit || doc.editing, run: () => void this.ctx.shell.toggleEdit() },
      { label: 'Ask an agent about this…', run: () => void this.ctx.tools.ask() },
      { label: 'Follow the agent', current: this.ctx.tools.follows, run: () => this.ctx.tools.toggleFollow() },
      { label: 'Open in VS Code', run: () => this.ctx.actions.openActiveInCode() },
      { label: 'Copy path', run: () => void this.ctx.actions.runFileAction('copy-path', doc.path) },
      { label: 'Copy relative path', run: () => void this.ctx.actions.runFileAction('copy-relative', doc.path) },
      { label: 'Reveal in File Explorer', run: () => void this.ctx.actions.runFileAction('reveal', doc.path) },
      'separator',
      { label: `Delete ${baseName(doc.path)}…`, run: () => void this.ctx.actions.runFileAction('delete', doc.path) }
    ]
    const box = anchor.getBoundingClientRect()
    openContextMenu({ x: box.left, y: box.bottom + 2, anchor: box, label: 'More actions', entries, returnFocus: anchor, onClose: () => this.ctx.bar.setMenuOpen('more', false) })
    this.ctx.bar.setMenuOpen('more', true)
  }

  entriesFor(spec: readonly FileMenuEntry[], path: string, kind: 'file' | 'folder'): ContextEntry[] {
    const entries: ContextEntry[] = spec.map((entry) => (entry === 'separator' ? entry : { label: entry.label, keys: entry.keys, disabled: entry.disabled, run: () => void this.ctx.actions.runFileAction(entry.id, path, kind) }))
    if (kind === 'file' && /\.(puml|plantuml|pu|iuml|mmd)$/i.test(path)) {
      entries.push('separator',
        { label: 'Copy diagram as SVG', run: () => void this.ctx.actions.exportDiagram(path, false) },
        { label: 'Save diagram as…', run: () => void this.ctx.actions.exportDiagram(path, true) })
    }
    return entries
  }

  openMenu(spec: readonly FileMenuEntry[], target: TreeTarget, x: number, y: number, returnFocus: HTMLElement): void {
    const context = treeActionContext(this.ctx)
    const extra = treeActionsFor({ path: target.path, kind: target.kind }, context).map((action): ContextEntry => ({ label: action.label({ path: target.path, kind: target.kind }), run: () => void action.run({ path: target.path, kind: target.kind }, context) }))
    const entries = this.entriesFor(spec, target.path, target.kind)
    openContextMenu({ x, y, label: target.kind === 'folder' ? 'Folder actions' : 'File actions', entries: extra.length > 0 ? [...entries, 'separator', ...extra] : entries, returnFocus })
  }

  openTabMenu(path: string, x: number, y: number, returnFocus: HTMLElement): void {
    const tabs = this.m.set?.tabs ?? []
    openContextMenu({ x, y, label: 'Tab actions', entries: this.entriesFor(tabMenu(tabs.findIndex((tab) => tab.path === path), tabs.length), path, 'file'), returnFocus })
  }

  sendProblems(text: string, anchor: HTMLElement): void {
    const sessions = this.liveSessions()
    const send = (paneId: string, title: string): void => {
      if (insertIntoSession(paneId, text)) toast(`Added to ${title}. Press Enter there to send it.`, 'info')
    }
    if (sessions.length === 0) {
      toast('Open a session to send problems to.', 'info')
      return
    }
    if (sessions.length === 1) {
      send(sessions[0].paneId, sessions[0].title)
      return
    }
    const box = anchor.getBoundingClientRect()
    openContextMenu({
      x: box.left, y: box.top, label: 'Send problems to', returnFocus: anchor,
      entries: [{ heading: 'Send to session' }, ...sessions.map((session) => ({ label: session.title, run: () => send(session.paneId, session.title) }))]
    })
  }

  sendPageElement(paneId: string, text: string, imagePath: string): boolean {
    const view = derivePanes(store.state).find((candidate) => candidate.pane.id === paneId)
    const tab = view && primaryTab(view)
    if (!view || !tab || tab.status === 'exited' || !this.liveSessions().some((session) => session.paneId === paneId)) {
      toast('That session is not open any more.', 'info')
      return false
    }
    const message = messageWithAttachments(tab.agent, [attachmentOf(imagePath)], text, store.state.info.shellCommand)
    sendChatMessage(tab.id, tab.agent, message)
    return true
  }
}
