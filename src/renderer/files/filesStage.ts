import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { FileDoc } from './fileDoc'
import { errorNote, loadingNote } from './loadNote'
import { editorPrefs, filesLayout, updateEditorPrefs } from './filesPrefs'
import { EditorSettings } from './editorSettings'
import { toggleQuickOpen } from '../components/quickOpen'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'
import { baseName } from './filesUtil'
import { hasDiskConflictHandler, offerDiskConflict } from './diskConflict'
import { selectMenu } from '../components/selectMenu'
import { DEFAULT_ENCODING, TEXT_ENCODINGS } from '../../shared/textEncodings'

const FILE_LIMITS = 'Text files up to 5 MB open here. Images, Markdown, HTML and diagrams also show as a preview.'

export class FilesStage {
  readonly el = h('div', { class: 'files-stage' })
  private readonly empty = h('div', { class: 'files-placeholder', id: 'files-empty' })
  private readonly welcome = h('div', { class: 'files-welcome' },
    icon(ICONS.folder),
    h('h2', {}, 'Open a file'),
    h('button', { type: 'button', onClick: () => toggleQuickOpen() }, icon(ICONS.file), 'Find a file', h('kbd', {}, 'Ctrl+P')),
    h('button', { type: 'button', onClick: () => {
      if (!filesLayout().explorer.open) this.ctx.inspector.toggleExplorer()
      this.ctx.explorer.setMode('search')
    } }, icon(ICONS.search), 'Search in project'))
  private readonly conflictText = h('span', { class: 'files-conflict-text' }, 'This file changed on disk.')
  private readonly reloadButton = h('button', { class: 'btn small', type: 'button', id: 'files-reload-theirs', onClick: () => void this.m.active()?.reload() }, 'Reload theirs')
  private readonly keepButton = h('button', { class: 'btn small', type: 'button', id: 'files-keep-mine', onClick: () => void this.m.active()?.overwrite() }, 'Keep mine (overwrite)')
  private readonly mergeButton = h('button', { class: 'btn small', type: 'button', id: 'files-merge', hidden: true, onClick: () => void this.mergeActive() }, 'Merge…')
  readonly conflict = h('div', { class: 'files-conflict', id: 'files-conflict', role: 'alert', hidden: true }, this.conflictText, this.mergeButton, this.reloadButton, this.keepButton)
  readonly editorSettings = new EditorSettings({ prefs: editorPrefs, change: (next) => this.ctx.shell.applyEditorPrefs(updateEditorPrefs(() => next)) })

  mount(): void {
    this.el.append(this.empty, this.ctx.preview.el, this.editorSettings.el)
  }

  constructor(private readonly ctx: FilesContext) {}

  private get m(): FilesModel {
    return this.ctx.m
  }

  renderStage(): void {
    const set = this.m.set
    const doc = this.m.active()
    const showPreview = this.previewing(doc)
    this.editorSettings.setVisible(doc !== null && doc.status === 'ready' && !showPreview)
    const sideDoc = set?.side ? set.docs.get(set.side) ?? null : null
    this.ctx.group.render(sideDoc)
    for (const saved of this.m.sets.values()) {
      for (const known of saved.docs.values()) {
        const isSide = saved === set && known === sideDoc
        if (!isSide && known.host.parentElement !== this.el) this.el.append(known.host)
        known.show(saved === set && known.status === 'ready' && (isSide || (known === doc && !showPreview)))
      }
    }
    if (!set) {
      this.ctx.preview.hide()
      this.showPlaceholder('Add a project to browse its files.')
      return
    }
    if (!doc) {
      this.ctx.preview.hide()
      this.empty.hidden = false
      delete this.empty.dataset.loading
      if (this.welcome.parentElement !== this.empty) this.empty.replaceChildren(this.welcome)
      return
    }
    if (showPreview && doc.previewKind) {
      this.empty.hidden = true
      const letter = this.m.statusFiles.find((file) => file.path === doc.path)
      this.ctx.preview.render({ kind: doc.previewKind, folder: set.folder, path: doc.path, text: doc.previewKind === 'image' && doc.status !== 'ready' ? '' : doc.text(), changed: this.m.isGit && letter !== undefined && !letter.untracked })
      return
    }
    this.ctx.preview.hide()
    if (doc.status === 'ready') {
      this.empty.hidden = true
      return
    }
    if (doc.status === 'idle' || doc.status === 'loading') {
      this.showLoading(`Opening ${baseName(doc.path)}…`)
      return
    }
    if (doc.status === 'missing') {
      this.showProblem(doc)
      return
    }
    if (doc.status === 'encoding') {
      this.showEncodingChoice(doc)
      return
    }
    this.showPlaceholder(doc.message, true, FILE_LIMITS)
  }

  /** A file that is not UTF-8: pick how to read it, instead of a dead end. */
  showEncodingChoice(doc: FileDoc): void {
    delete this.empty.dataset.loading
    this.empty.hidden = false
    const pick = h('select', { id: 'files-encoding-choice', 'aria-label': 'Encoding' }, ...TEXT_ENCODINGS.filter((entry) => entry.id !== DEFAULT_ENCODING).map((entry) => h('option', { value: entry.id }, entry.label)))
    const open = h('button', { class: 'btn small primary', type: 'button', id: 'files-encoding-open', onClick: () => {
      void doc.reopenWithEncoding((pick as HTMLSelectElement).value).then((ok) => {
        if (!ok) this.ctx.status.setFlash("That encoding can't read this file.")
        this.ctx.shell.renderAll()
      })
    } }, 'Open')
    this.empty.replaceChildren(
      h('p', {}, doc.message),
      h('div', { class: 'files-encoding-row' }, selectMenu(pick as HTMLSelectElement), open),
      h('button', { class: 'btn small', type: 'button', onClick: () => this.ctx.actions.openActiveInCode() }, 'Open in VS Code')
    )
  }

  showLoading(text: string): void {
    if (!this.empty.hidden && this.empty.dataset.loading === text) return
    this.empty.hidden = false
    this.empty.dataset.loading = text
    this.empty.replaceChildren(loadingNote(text))
  }

  showProblem(doc: FileDoc): void {
    delete this.empty.dataset.loading
    this.empty.hidden = false
    this.empty.replaceChildren(errorNote("Couldn't open this file.", () => void this.retryDoc(doc), doc.message))
  }

  private async mergeActive(): Promise<void> {
    const snapshot = await this.m.active()?.conflictSnapshot()
    if (!snapshot) {
      this.ctx.status.setFlash("Can't read the file on disk to merge it.")
      return
    }
    offerDiskConflict(snapshot)
  }

  async retryDoc(doc: FileDoc): Promise<void> {
    await doc.retry()
    this.ctx.shell.renderAll()
  }

  showPlaceholder(text: string, withCode = false, detail = ''): void {
    delete this.empty.dataset.loading
    this.empty.hidden = false
    this.empty.replaceChildren(h('p', {}, text), ...(detail ? [h('p', { class: 'files-limits' }, detail)] : []), ...(withCode ? [h('button', { class: 'btn small', type: 'button', onClick: () => this.ctx.actions.openActiveInCode() }, 'Open in VS Code')] : []))
  }

  previewing(doc: FileDoc | null): boolean {
    if (!doc || !doc.canPreview || !doc.previewing || doc.changes) return false
    return doc.status === 'ready' || doc.previewKind === 'image'
  }

  /** The caret moved: redraws the symbol crumbs only. */
  renderSymbols(): void {
    const doc = this.m.active()
    this.ctx.bar.setSymbols(doc?.path ?? null, doc?.status === 'ready' ? this.ctx.nav.breadcrumb().map((item) => item.name) : [])
  }

  renderBar(): void {
    const doc = this.m.active()
    const ready = doc?.status === 'ready'
    this.ctx.bar.render({
      path: doc?.path ?? null,
      canDiff: !!doc && ready && !doc.deleted && !doc.noRepo,
      changes: doc?.changes ?? false,
      added: doc?.stat?.added ?? null,
      removed: doc?.stat?.removed ?? null,
      canPreview: !!doc && doc.canPreview,
      previewing: (doc?.previewing ?? false) && !doc?.changes,
      diagram: doc?.previewKind === 'plantuml' || doc?.previewKind === 'mermaid',
      hasSource: ready,
      inspectorOpen: filesLayout().inspector.open,
      inspectorFits: this.ctx.inspector.fits.matches,
      explorerOpen: filesLayout().explorer.open,
      deletedName: doc?.deleted ? doc.path : null,
      canBack: this.ctx.nav.canBack,
      canForward: this.ctx.nav.canForward,
      symbols: ready ? this.ctx.nav.breadcrumb().map((item) => item.name) : [],
      sideBySide: doc?.sideBySide ?? false
    })
    if (!doc) return
    this.conflict.hidden = !doc.conflict
    this.mergeButton.hidden = doc.gone || !hasDiskConflictHandler()
    this.conflictText.textContent = doc.gone ? 'This file was deleted on disk.' : 'This file changed on disk.'
    this.reloadButton.hidden = doc.gone
    this.keepButton.textContent = doc.gone ? 'Keep mine (recreate)' : 'Keep mine (overwrite)'
  }
}
