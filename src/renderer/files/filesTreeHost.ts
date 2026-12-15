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
import type { SideView } from './sideViewRegistry'

export class FilesTreeHost {
  private readonly treeGate = new LatestGate()
  private readonly newFolderGate = new LatestGate()

  constructor(private readonly ctx: FilesContext) {}

  private get m(): FilesModel {
    return this.ctx.m
  }

  cancel(): void {
    this.treeGate.cancel()
    this.newFolderGate.cancel()
  }

  async loadTree(): Promise<void> {
    const target = this.m.target
    if (!target) return
    const ticket = this.treeGate.begin()
    const [listing, git] = await Promise.all([
      api.projectFiles(target.folder).catch((error: Error) => ({ ok: false as const, error: error.message })),
      api.gitStatus(target.folder).catch(() => null)
    ])
    if (!ticket.current()) return
    const status = new Map<string, string>()
    this.m.statusFiles = git?.ok ? git.status.files : []
    this.ctx.explorer.setChangesStatus(git === null || (!git.ok && this.m.isGit) ? 'error' : 'ready')
    if (git?.ok) for (const file of git.status.files) status.set(file.path, statusLetter(file))
    this.ctx.explorer.tree.setData(listing.ok ? listing.files : [], status, listing.ok ? '' : listing.error)
    const set = this.m.set
    if (set) {
      if (listing.ok) set.prefix = listing.prefix
      this.ctx.explorer.setActive(set.active)
    }
    this.ctx.explorer.setChanges(this.m.statusFiles.map((file) => ({ path: file.path, letter: statusLetter(file) })))
    this.ctx.review.renderReview()
    this.ctx.stage.renderStage()
    void this.loadNewFolders(target)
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
      retry: () => void ctx.tree.retryTree()
    },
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
