import { pathForms, type FileActionId } from '../../shared/fileMenus'
import { api } from '../api'
import { openInVsCode, addToPrompt } from './filesActions'
import { deletePrompt } from './treeAction'
import { confirmDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'

const TOUCH_REFRESH_MS = 8000

export class FileActions {

  constructor(private readonly ctx: FilesContext) {}

  private get m(): FilesModel {
    return this.ctx.m
  }

  async copyText(text: string, done: string): Promise<void> {
    try {
      await api.writeClipboard(text)
      this.ctx.status.setFlash(done)
    } catch {
      toast('Could not copy to the clipboard.')
    }
  }

  async exportDiagram(path: string | undefined, save: boolean): Promise<void> {
    if (!path) return
    const doc = await this.ctx.tabs.openFile(path, { pin: true })
    if (!doc || this.m.active() !== doc) return
    if (doc.changes) await doc.toggleChanges()
    if (this.m.active() !== doc) return
    this.ctx.shell.setPreview(true)
    this.ctx.shell.renderAll()
    if (save) await this.ctx.preview.saveDiagram()
    else await this.ctx.preview.copyDiagram()
  }

  async runFileAction(id: FileActionId, path: string, kind: 'file' | 'folder' = 'file'): Promise<void> {
    if (this.m.deletionPending) return
    const set = this.m.set
    if (!set) return
    const forms = pathForms(set.folder, set.prefix, path)
    const tabs = set.tabs.map((tab) => tab.path)
    switch (id) {
      case 'open': return void (await this.ctx.tabs.openFile(path, { pin: true, focus: true }))
      case 'open-new-tab': return void (await this.ctx.tabs.openFile(path, { pin: true }))
      case 'open-side': return void (await this.ctx.tabs.openToSide(path))
      case 'toggle': return this.ctx.explorer.tree.toggleFolder(path)
      case 'delete': return this.deletePaths(this.ctx.explorer.tree.targetsFor(path))
      case 'new-file': return this.ctx.explorer.tree.startNew('file', path)
      case 'new-folder': return this.ctx.explorer.tree.startNew('folder', path)
      case 'rename': return this.ctx.explorer.tree.startRename(path)
      case 'add-prompt':
        if (kind === 'file') addToPrompt(path, undefined, set.prefix)
        return
      case 'copy-path': return this.copyText(forms.absolute, 'Path copied')
      case 'copy-relative': return this.copyText(forms.relative, 'Relative path copied')
      case 'open-code': {
        const doc = set.docs.get(path)
        if (kind === 'file') openInVsCode(set.folder, path, doc?.editor ? doc.editor.cursor().line : undefined)
        return
      }
      case 'reveal':
        return api.revealProjectPath(set.folder, path).then(
          (result) => { if (!result.ok) toast('Could not show that in the file manager.') },
          () => toast('Could not show that in the file manager.')
        )
      case 'show-changes': {
        await this.ctx.tabs.openFile(path, { pin: true })
        const doc = this.m.active()
        if (doc && !doc.changes) await doc.toggleChanges()
        return
      }
      case 'close': return this.ctx.tabs.closeFile(path)
      case 'close-others': return this.ctx.tabs.closeMany(tabs.filter((known) => known !== path))
      case 'close-right': {
        const at = tabs.indexOf(path)
        return at === -1 ? undefined : this.ctx.tabs.closeMany(tabs.slice(at + 1))
      }
      default: return
    }
  }

  async deletePath(path: string, kind: 'file' | 'folder'): Promise<void> {
    return this.deletePaths([{ path, kind }])
  }

  async deletePaths(targets: ReadonlyArray<{ path: string; kind: 'file' | 'folder' }>): Promise<void> {
    const set = this.m.set
    if (!set || this.m.deletionPending || targets.length === 0) return
    // Keep the consent snapshot stable until Trash resolves, including across view changes.
    this.m.deletionPending = true
    this.ctx.shell.cancelActivation()
    this.ctx.el.inert = true
    this.ctx.el.setAttribute('aria-busy', 'true')
    const covers = (doc: { path: string }): boolean => targets.some((target) => doc.path === target.path || (target.kind === 'folder' && doc.path.startsWith(`${target.path}/`)))
    try {
      const affected = [...set.docs.values()].filter(covers)
      const dirty = affected.filter((doc) => doc.dirty)
      const destination = navigator.platform.startsWith('Win') ? 'Recycle Bin' : 'Trash'
      const prompt = deletePrompt(targets, dirty.map((doc) => doc.path), destination)
      const confirmed = await confirmDialog({ title: prompt.title, body: prompt.body, confirmLabel: dirty.length ? `${prompt.confirmLabel} and discard changes` : prompt.confirmLabel })
      if (!confirmed) return
      toast(`Moving ${targets.length === 1 ? pathForms(set.folder, set.prefix, targets[0].path).relative : `${targets.length} items`} to ${destination}…`, 'info')
      const gone: typeof targets[number][] = []
      let failure = ''
      for (const target of targets) {
        const result = await api.trashProjectPath(set.folder, pathForms(set.folder, set.prefix, target.path).relative).catch((error: Error) => ({ ok: false as const, error: error.message }))
        if (result.ok) gone.push(target)
        else failure = result.error
      }
      if (failure) toast(failure)
      const removed = (doc: { path: string }): boolean => gone.some((target) => doc.path === target.path || (target.kind === 'folder' && doc.path.startsWith(`${target.path}/`)))
      for (const doc of affected.filter(removed)) { doc.destroy(); set.docs.delete(doc.path) }
      set.tabs = set.tabs.filter((tab) => !removed(tab))
      if (!set.tabs.some((tab) => tab.path === set.active)) set.active = set.tabs[0]?.path ?? null
      this.ctx.tabs.persistTabs(set)
      if (this.m.set === set) {
        this.ctx.shell.renderAll()
        await this.ctx.tree.loadTree()
        const active = set.active ? this.ctx.tabs.docFor(set.active) : null
        if (active) await this.ctx.tabs.loadActive(active)
      }
    } finally {
      this.m.deletionPending = false
      this.ctx.el.inert = false
      this.ctx.el.removeAttribute('aria-busy')
      if (this.m.visible && this.ctx.shell.needsActivation()) {
        void this.ctx.shell.activateTarget({ projectId: set.projectId, folder: set.folder }).then((active) => {
          if (!active) return
          void this.ctx.inspector.refreshTouches()
          this.ctx.shell.refreshTouchesSoon()
          void this.ctx.shell.takeRequest()
        })
      }
    }
  }

  openActiveInCode(): void {
    const doc = this.m.active()
    if (doc && this.m.set) openInVsCode(this.m.set.folder, doc.path, doc.editor ? doc.editor.cursor().line : undefined)
  }

  async openActiveInBrowser(): Promise<void> {
    const doc = this.m.active()
    if (!doc || !this.m.set) return
    const result = await api.openFileInBrowser(this.m.set.folder, doc.path).catch(() => null)
    if (!result?.ok) toast('Could not open that in the browser.')
  }
}
