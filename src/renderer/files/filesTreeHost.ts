import { statusLetter } from '../../shared/gitStatus'
import { api } from '../api'
import { type FilesTarget } from './filesActions'
import { LatestGate } from './asyncGuard'
import { ignoredToast, type UntrackedFolder } from '../../shared/gitIgnore'
import { toast } from '../components/toast'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'
import { treeMenu } from '../../shared/fileMenus'
import { focusPane } from '../actions'
import { openContextMenu } from '../components/contextMenu'
import { toggleQuickOpen } from '../components/quickOpen'
import { Explorer } from './explorer'
import { filesLayout, updateLayout } from './filesPrefs'
import { normalizeFolder } from '../../shared/folderKey'
import { toProjectPath, toRepoPath } from '../../shared/projectPaths'
import { PROBE_MAX_PATHS } from '../../shared/explorerIpc'
import { emitPathsMoved, type PathMove } from './treeAction'
import { createOnDisk, moveOnDisk } from './treeDisk'
import { treeActionContext } from './treeActionContext'
import type { SideView } from './sideViewRegistry'

const PATCH_DEBOUNCE_MS = 100
const STATUS_DEBOUNCE_MS = 700

export class FilesTreeHost {
  private readonly treeGate = new LatestGate()
  private readonly newFolderGate = new LatestGate()
  private readonly statusGate = new LatestGate()
  private readonly pending = new Set<string>()
  private patchTimer = 0
  private statusTimer = 0

  constructor(private readonly ctx: FilesContext) {
    api.onFilesChanged((key, paths) => this.onWatch(key, paths))
  }

  private get m(): FilesModel {
    return this.ctx.m
  }

  cancel(): void {
    this.treeGate.cancel()
    this.newFolderGate.cancel()
    this.statusGate.cancel()
    window.clearTimeout(this.patchTimer)
    window.clearTimeout(this.statusTimer)
    this.pending.clear()
  }

  showIgnored(): boolean {
    return filesLayout().explorer.showIgnored === true
  }

  setShowIgnored(on: boolean): void {
    if (on === this.showIgnored()) return
    updateLayout((layout) => ({ ...layout, explorer: { ...layout.explorer, showIgnored: on } }))
    void this.loadTree()
  }

  // A watcher batch patches the tree from what is on disk now; git status follows once things settle.
  onWatch(key: string, paths: readonly string[]): void {
    const target = this.m.target
    if (!target || !this.m.visible || normalizeFolder(target.folder) !== key) return
    if (paths.length === 0) {
      this.pending.clear()
      void this.loadTree()
      return
    }
    for (const path of paths) this.pending.add(path)
    window.clearTimeout(this.patchTimer)
    this.patchTimer = window.setTimeout(() => void this.flushPatch(), PATCH_DEBOUNCE_MS)
  }

  private async flushPatch(): Promise<void> {
    const target = this.m.target
    const set = this.m.set
    if (!target || !set || this.pending.size === 0) return
    const paths = [...this.pending]
    this.pending.clear()
    if (paths.length > PROBE_MAX_PATHS) {
      void this.loadTree()
      return
    }
    const result = await api.explorer.probe(target.folder, paths).catch(() => null)
    if (this.m.target !== target) return
    if (!result?.ok) {
      void this.loadTree()
      return
    }
    const changes = result.entries.map((entry) => ({ path: toRepoPath(set.prefix, entry.path), kind: entry.kind, ignored: entry.ignored }))
    this.ctx.explorer.tree.applyPatch(changes, this.showIgnored())
    this.scheduleStatus()
  }

  private scheduleStatus(): void {
    window.clearTimeout(this.statusTimer)
    this.statusTimer = window.setTimeout(() => void this.refreshStatus(), STATUS_DEBOUNCE_MS)
  }

  private async refreshStatus(): Promise<void> {
    const target = this.m.target
    if (!target) return
    const ticket = this.statusGate.begin()
    const git = await api.gitStatus(target.folder).catch(() => null)
    if (!ticket.current() || this.m.target !== target) return
    this.m.statusFiles = git?.ok ? git.status.files : this.m.statusFiles
    this.ctx.explorer.setChangesStatus(git === null || (!git.ok && this.m.isGit) ? 'error' : 'ready')
    if (git?.ok) {
      const status = new Map<string, string>()
      for (const file of git.status.files) status.set(file.path, statusLetter(file))
      this.ctx.explorer.tree.setStatus(status)
      this.ctx.explorer.setChanges(this.m.statusFiles.map((file) => ({ path: file.path, letter: statusLetter(file) })))
      this.ctx.review.renderReview()
      this.ctx.stage.renderStage()
      void this.loadNewFolders(target)
    }
  }

  /** Writes a new file or folder and shows it at once; a file opens in the editor. */
  async createEntry(path: string, kind: 'file' | 'folder'): Promise<string | null> {
    const set = this.m.set
    if (!set) return 'No project is open.'
    const error = await createOnDisk({ folder: set.folder, prefix: set.prefix }, path, kind)
    if (error) return error
    this.ctx.explorer.tree.addEntry(path, kind)
    this.scheduleStatus()
    if (kind === 'file') void this.ctx.tabs.openFile(path, { pin: true, focus: true })
    return null
  }

  async moveEntries(moves: readonly PathMove[]): Promise<void> {
    const set = this.m.set
    if (!set) return
    const { done, error } = await moveOnDisk({ folder: set.folder, prefix: set.prefix }, moves)
    for (const move of done) this.ctx.explorer.tree.noteMoved(move.from, move.to)
    emitPathsMoved(done)
    if (done.length > 0) this.scheduleStatus()
    if (error) toast(error)
  }

  async loadTree(): Promise<void> {
    const target = this.m.target
    if (!target) return
    const ticket = this.treeGate.begin()
    const tree = this.ctx.explorer.tree
    const empty = tree.emptyFolders()
    const [listing, git] = await Promise.all([
      api.explorer.list(target.folder, this.showIgnored()).catch((error: Error) => ({ ok: false as const, error: error.message })),
      api.gitStatus(target.folder).catch(() => null)
    ])
    if (!ticket.current()) return
    const status = new Map<string, string>()
    this.m.statusFiles = git?.ok ? git.status.files : []
    this.ctx.explorer.setChangesStatus(git === null || (!git.ok && this.m.isGit) ? 'error' : 'ready')
    if (git?.ok) for (const file of git.status.files) status.set(file.path, statusLetter(file))
    const set = this.m.set
    if (set && listing.ok) set.prefix = listing.prefix
    tree.setData(listing.ok
      ? { files: listing.files, status, ignored: listing.ignored, folders: empty, truncated: listing.truncated, ignoredMore: listing.ignoredMore }
      : { files: [], status, note: listing.error })
    if (set) this.ctx.explorer.setActive(set.active)
    if (listing.ok && empty.length > 0 && set) void this.verifyFolders(target, empty, set.prefix)
    this.ctx.explorer.setChanges(this.m.statusFiles.map((file) => ({ path: file.path, letter: statusLetter(file) })))
    this.ctx.review.renderReview()
    this.ctx.stage.renderStage()
    void this.loadNewFolders(target)
  }

  private async verifyFolders(target: FilesTarget, folders: readonly string[], prefix: string): Promise<void> {
    const result = await api.explorer.probe(target.folder, folders.slice(0, PROBE_MAX_PATHS).map((path) => toProjectPath(prefix, path))).catch(() => null)
    if (!result?.ok || this.m.target !== target) return
    const gone = result.entries.filter((entry) => entry.kind === null).map((entry) => ({ path: toRepoPath(prefix, entry.path), kind: null }))
    if (gone.length > 0) this.ctx.explorer.tree.applyPatch(gone, this.showIgnored())
  }

  // Folders of new files fold into one row. Reading their size can take a moment, so Changes shows the plain list first.
  async loadNewFolders(target: FilesTarget): Promise<void> {
    const ticket = this.newFolderGate.begin()
    if (!this.m.statusFiles.some((file) => file.untracked)) {
      this.setNewFolders([])
      return
    }
    const result = await api.gitUntrackedFolders(target.folder).catch(() => null)
    if (!ticket.current() || this.m.target !== target) return
    this.setNewFolders(result?.ok ? result.folders : [])
  }

  setNewFolders(folders: UntrackedFolder[]): void {
    const same = folders.length === this.m.newFolders.length && folders.every((folder, at) => JSON.stringify(folder) === JSON.stringify(this.m.newFolders[at]))
    this.m.newFolders = folders
    if (same) return
    this.ctx.explorer.setNewFolders(folders)
    this.ctx.review.renderReview(false)
  }

  async ignoreFolder(folder: UntrackedFolder): Promise<void> {
    const target = this.m.target
    if (!target) return
    const result = await api.gitIgnoreAdd({ folder: target.folder, path: folder.path }).catch(() => ({ ok: false as const, error: 'Could not update the .gitignore.' }))
    if (!result.ok) {
      toast(result.error)
      return
    }
    toast(ignoredToast(folder.path), 'info')
    if (this.m.target === target) await this.loadTree()
  }

  async retryTree(): Promise<void> {
    if (!this.m.target) return
    this.ctx.explorer.tree.setLoading(true, true)
    this.ctx.explorer.setChangesStatus('loading')
    await this.loadTree()
    this.ctx.explorer.tree.setLoading(false)
  }
}

/** The left column, wired to the controllers. Built once by the shell. */
export function createExplorer(ctx: FilesContext, sideViews: readonly SideView[]): Explorer {
  return new Explorer({
    sideViews,
    tree: {
      open: (path, pin, focus) => void ctx.tabs.openFile(path, { pin, focus }),
      action: (id, target) => void ctx.actions.runFileAction(id, target.path, target.kind),
      menu: (target, x, y, returnFocus) => ctx.menus.openMenu(treeMenu(target.kind, target.open), target, x, y, returnFocus),
      retry: () => void ctx.tree.retryTree(),
      commit: (edit, name) => {
        const parent = edit.mode === 'new' ? edit.parent : edit.path.includes('/') ? edit.path.slice(0, edit.path.lastIndexOf('/')) : ''
        const to = parent === '' ? name : `${parent}/${name}`
        if (edit.mode === 'new') return ctx.tree.createEntry(to, edit.kind)
        return ctx.tree.moveEntries([{ from: edit.path, to, kind: edit.kind }]).then(() => null)
      },
      move: (moves) => void ctx.tree.moveEntries(moves),
      remove: (targets) => void ctx.actions.deletePaths(targets)
    },
    treeActions: () => treeActionContext(ctx),
    showIgnored: () => ctx.tree.showIgnored(),
    setShowIgnored: (on) => ctx.tree.setShowIgnored(on),
    refresh: () => void ctx.tree.retryTree(),
    search: {
      folder: () => ctx.m.target?.folder ?? null,
      run: (folder, request) => api.searchFiles(folder, request),
      open: (path, line) => void ctx.tabs.openFile(path, { pin: true, focus: true, line }),
      replace: (request, replacement) => void ctx.tools.replace(request, replacement)
    },
    review: {
      open: (path) => void ctx.review.reviewOpen(path),
      toggleViewed: (path, viewed) => ctx.review.toggleViewed(path, viewed),
      step: (direction) => void ctx.review.reviewStep(direction),
      note: (text) => {
        if (ctx.m.set) ctx.m.set.review.note = text
        ctx.review.renderReview(false)
      },
      send: (anchor) => ctx.review.sendReview(anchor),
      setScope: (scope) => ctx.review.setReviewScope(scope),
      comment: { jump: (id) => void ctx.review.jumpToComment(id), edit: (id) => void ctx.review.jumpToComment(id, true), remove: (id) => void ctx.review.deleteComment(id) },
      all: { openFile: (folder, path) => void ctx.review.openAcross(folder, path), jumpToSession: (paneId) => focusPane(paneId) },
      commit: () => void ctx.review.commitChanges(),
      discard: (path) => void ctx.review.discardFile(path),
      ignoreFolder: (folder) => void ctx.tree.ignoreFolder(folder),
      stale: () => void ctx.tools.stale()
    },
    goToFile: () => toggleQuickOpen(),
    openLocation: (button, worktreesFirst) => ctx.menus.openLocationMenu(button, worktreesFirst),
    openBranches: (button) => void ctx.menus.showBranchMenu(button),
    ignoreFolder: (folder) => void ctx.tree.ignoreFolder(folder),
    hide: () => ctx.inspector.toggleExplorer(),
    retryChanges: () => void ctx.tree.retryTree(),
    retryOpen: () => void ctx.inspector.refreshTouches(),
    rowMenu: (path, x, y, returnFocus) => openContextMenu({ x, y, label: 'File actions', entries: ctx.menus.entriesFor(treeMenu('file', false), path, 'file'), returnFocus }),
    openRow: (path, pin) => void ctx.tabs.openFile(path, { pin, focus: false })
  })
}
