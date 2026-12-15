import { pathForms, type FileActionId } from '../../shared/fileMenus'
import { api } from '../api'
import { openInVsCode, addToPrompt } from './filesActions'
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
      case 'delete': return this.deletePath(path, kind)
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
    const set = this.m.set
    if (!set || this.m.deletionPending) return
    // Keep the consent snapshot stable until Trash resolves, including across view changes.
    this.m.deletionPending = true
    this.ctx.shell.cancelActivation()
    this.ctx.el.inert = true
    this.ctx.el.setAttribute('aria-busy', 'true')
    try {
      const affected = [...set.docs.values()].filter((doc) => doc.path === path || (kind === 'folder' && doc.path.startsWith(`${path}/`)))
      const dirty = affected.filter((doc) => doc.dirty)
      const destination = navigator.platform.startsWith('Win') ? 'Recycle Bin' : 'Trash'
      const confirmed = await confirmDialog({
        title: `Move ${kind} to ${destination}?`,
        body: `${pathForms(set.folder, set.prefix, path).relative}${kind === 'folder' ? '\nThis includes the folder and everything inside it.' : ''}\n${dirty.length ? `Unsaved changes will be discarded in:\n${dirty.map((doc) => doc.path).join('\n')}\n` : ''}Move to ${destination}?`,
        confirmLabel: dirty.length ? `Discard changes and move to ${destination}` : `Move to ${destination}`
      })
      if (!confirmed) return
      toast(`Moving ${pathForms(set.folder, set.prefix, path).relative} to ${destination}…`, 'info')
      const result = await api.trashProjectPath(set.folder, pathForms(set.folder, set.prefix, path).relative).catch((error: Error) => ({ ok: false as const, error: error.message }))
      if (!result.ok) { toast(result.error); return }
      for (const doc of affected) { doc.destroy(); set.docs.delete(doc.path) }
      set.tabs = set.tabs.filter((tab) => tab.path !== path && !(kind === 'folder' && tab.path.startsWith(`${path}/`)))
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
