import { DEFAULT_ENCODING } from '../../shared/textEncodings'
import type { DiskConflict } from './diskConflict'
import { documentSaved } from './debug/savedHook'
import { toProjectPath } from '../../shared/projectPaths'
import { registerLspFolder } from './lsp/lspWorkspace'
import { api } from '../api'
import { h } from '../dom'
import { toast } from '../components/toast'
import type { CursorInfo, EditorAnnotations, EditorModule, EditorTheme, FileEditor, HoverTip, OutlineItem, SideBySideFactory, SideBySideView } from './editorApi'
import { loadEditorModule } from './editorLoader'
import type { DiffStat } from './diffStat'
import { previewByDefault, previewKind } from '../../shared/filePreview'
import { requestEditorConfig } from './codeNavApi'
import { indentSettings } from './indentRules'
import { lineCount } from './lineCount'
import type { ProblemMark } from './problemMarks'
import type { EditorPrefs } from '../../shared/filesLayout'

type StatModule = typeof import('./diffStat')

let statModule: Promise<StatModule> | null = null

const loadStatModule = (): Promise<StatModule> => (statModule ??= import('./diffStat'))

const NOT_SHOWN = {
  large: 'This file is larger than 5 MB, so only its first part is shown.',
  binary: 'This is a binary file, so it is not shown here.',
  encoding: "This file isn't UTF-8. Choose the encoding to read it in."
}

export type DocStatus = 'idle' | 'loading' | 'ready' | 'binary' | 'large' | 'encoding' | 'missing'

export interface DocHooks {
  theme(): EditorTheme
  /** The remembered editor look: font size and word wrap. */
  prefs(): EditorPrefs
  /** Something the view shows changed: dirty, mode, conflict, status. */
  changed(doc: FileDoc): void
  /** The first edit pins a preview tab. */
  edited(doc: FileDoc): void
  cursor(doc: FileDoc, info: CursorInfo): void
  outlineChanged(doc: FileDoc): void
  /** Ctrl+click on a name at a document position. */
  goto(doc: FileDoc, pos: number): void
  /** What resting the pointer on the name at a position shows. */
  hover(doc: FileDoc, pos: number): Promise<HoverTip | null>
  /** The document is being destroyed: features that hold its editor let go of it. */
  closed(doc: FileDoc): void
}

const FONT_VAR = '--editor-font-size'

export type SaveOutcome = 'saved' | 'conflict' | 'failed'

/** One open file: its editor, the text last seen on disk and the edit / changes / conflict state. Lives as long as its tab. */
export class FileDoc {
  readonly host = h('div', { class: 'files-editor', hidden: true })
  status: DocStatus = 'idle'
  message = ''
  editor: FileEditor | null = null
  mtimeMs = 0
  savedText = ''
  dirty = false
  /** The file cannot be written (its permissions say so): it opens read-only and stays that way. */
  readOnlyFile = false
  /** The text is the start of a file too big to open whole, so it cannot be saved. */
  truncated = false
  /** How the file's bytes are read and written; UTF-8 unless the person chose another. */
  encoding: string = DEFAULT_ENCODING
  /** The encoding of the bytes on disk now; it differs from `encoding` between choosing a save encoding and saving. */
  diskEncoding: string = DEFAULT_ENCODING
  changes = false
  conflict = false
  deleted = false
  /** The file was removed on disk while this tab is open; saving writes it again. */
  gone = false
  /** Not inside a git repository: there is nothing to compare with. */
  noRepo = false
  stat: DiffStat | null = null
  /** Markdown, HTML and images show rendered; the Source button turns this off. */
  previewing: boolean
  newFile = false
  private loading: Promise<void> | null = null
  private destroyed = false
  private toggling: Promise<void> = Promise.resolve()
  private baseText: string | null | undefined
  private side: SideBySideView | null = null
  private module: EditorModule | null = null
  private statTimer: number | undefined
  private outlineTimer: number | undefined
  private symbols: OutlineItem[] = []

  constructor(readonly folder: string, readonly path: string, private readonly hooks: DocHooks, readonly prefix = '') {
    this.previewing = previewByDefault(path)
  }

  get previewKind(): ReturnType<typeof previewKind> {
    return previewKind(this.path)
  }

  get canPreview(): boolean {
    return this.previewKind !== null && !this.deleted
  }

  setPreview(on: boolean): void {
    if (this.previewing === on) return
    this.previewing = on
    this.hooks.changed(this)
  }

  /** The text in the editor (empty before the file loaded). */
  text(): string {
    return this.editor?.getText() ?? ''
  }

  annotate(annotations: EditorAnnotations): void {
    this.editor?.annotate(annotations)
  }

  addedLines(): number[] {
    return this.changes ? this.editor?.addedLines() ?? [] : []
  }

  ensureLoaded(): Promise<void> {
    if (this.status !== 'idle') return this.loading ?? Promise.resolve()
    this.status = 'loading'
    this.loading = this.load().finally(() => {
      this.loading = null
      this.hooks.changed(this)
    })
    return this.loading
  }

  /** Reads the file again after it could not be opened. */
  retry(): Promise<void> {
    if (this.status === 'loading') return this.loading ?? Promise.resolve()
    this.status = 'idle'
    this.message = ''
    this.hooks.changed(this)
    return this.ensureLoaded()
  }

  private async load(): Promise<void> {
    let result: Awaited<ReturnType<FileDoc['readDisk']>>
    let module: EditorModule
    try {
      ;[result, module] = await Promise.all([this.readDisk().catch((error: Error) => ({ ok: false as const, error: error.message })), loadEditorModule()])
    } catch {
      this.status = 'missing'
      this.message = "Couldn't open this editor. Try again."
      return
    }
    if (this.destroyed) return
    if (!result.ok) {
      if (await this.openDeleted(module, result.error)) return
      if (this.destroyed) return
      this.status = 'missing'
      this.message = result.error
      return
    }
    if (result.text === null && result.reason === 'large') {
      const head = await api.workbench.readHead(this.folder, this.path).catch(() => null)
      if (this.destroyed) return
      if (head?.ok && head.text !== null) {
        this.truncated = true
        this.takeText(module, head, NOT_SHOWN.large)
        return
      }
    }
    if (result.text === null) {
      this.status = result.reason === 'large' ? 'large' : result.reason === 'encoding' ? 'encoding' : 'binary'
      this.message = NOT_SHOWN[result.reason]
      return
    }
    this.takeText(module, result, '')
  }

  private takeText(module: EditorModule, result: Extract<Awaited<ReturnType<FileDoc['readDisk']>>, { ok: true; text: string }>, note: string): void {
    this.mtimeMs = result.mtimeMs
    this.savedText = result.text
    this.readOnlyFile = result.readOnly === true || this.truncated
    this.message = note
    this.mount(module, result.text, this.readOnlyFile)
    this.status = 'ready'
    void this.refreshStat()
  }

  private readDisk() {
    return this.diskEncoding === DEFAULT_ENCODING ? api.projectFile(this.folder, this.path) : api.workbench.readFile(this.folder, this.path, this.diskEncoding)
  }

  private writeDisk(text: string, expectedMtime: number) {
    return this.encoding === DEFAULT_ENCODING && this.diskEncoding === DEFAULT_ENCODING
      ? api.writeProjectFile(this.folder, this.path, text, expectedMtime)
      : api.workbench.writeFile(this.folder, this.path, text, expectedMtime, this.encoding, this.diskEncoding)
  }

  /** Opens the bytes again as the chosen encoding, dropping the buffer's edits. Resolves false when the file cannot be read that way. */
  async reopenWithEncoding(encoding: string): Promise<boolean> {
    const result = await api.workbench.readFile(this.folder, this.path, encoding).catch(() => null)
    if (this.destroyed || !result?.ok || result.text === null) return false
    this.encoding = encoding
    this.diskEncoding = encoding
    if (this.editor) {
      this.editor.setText(result.text)
      this.editor.markSaved()
      this.mtimeMs = result.mtimeMs
      this.savedText = result.text
      this.dirty = false
      this.conflict = false
      this.hooks.changed(this)
      this.notifyOutline()
      return true
    }
    const module = this.module ?? (await loadEditorModule())
    this.takeText(module, result, '')
    this.hooks.changed(this)
    return true
  }

  /** The next save writes the buffer in this encoding. The text in the editor does not change. */
  saveWithEncoding(encoding: string): void {
    if (encoding === this.encoding) return
    this.encoding = encoding
    this.dirty = true
    this.hooks.changed(this)
  }

  private async openDeleted(module: EditorModule, error: string): Promise<boolean> {
    if (!/no longer exists/.test(error)) return false
    const result = await api.fileAgainstBase(this.folder, this.path).catch(() => null)
    if (this.destroyed || !result?.ok || !result.deleted) return false
    this.deleted = true
    this.mount(module, '', true)
    this.editor?.showChanges(result.base)
    this.changes = true
    this.stat = { added: 0, removed: lineCount(result.base) }
    this.status = 'ready'
    return true
  }

  private mount(module: EditorModule, text: string, readOnly: boolean): void {
    this.module = module
    registerLspFolder(this.folder, this.prefix)
    const prefs = this.hooks.prefs()
    this.host.style.setProperty(FONT_VAR, `${prefs.fontSize}px`)
    const editor = module.createEditor(this.host, { text, path: this.path, folder: this.folder, projectPath: toProjectPath(this.prefix, this.path), readOnly, theme: this.hooks.theme(), wrap: prefs.wrap })
    editor.onDirty(() => {
      const dirty = editor.isModified()
      if (dirty && !this.dirty) this.hooks.edited(this)
      this.dirty = dirty
      this.hooks.changed(this)
      this.scheduleOutline()
      window.clearTimeout(this.statTimer)
      this.statTimer = window.setTimeout(() => void this.recomputeStat(), 400)
    })
    editor.onChanges(() => this.hooks.changed(this))
    editor.onCursor((info) => this.hooks.cursor(this, info))
    editor.onLanguage(() => this.notifyOutline())
    editor.onGoto((pos) => this.hooks.goto(this, pos))
    editor.setHover((pos) => this.hooks.hover(this, pos))
    this.editor = editor
    void this.applyEditorConfig(editor)
  }

  /** Indentation from the project's `.editorconfig`; without one, or if it cannot be read, the editor keeps its defaults. */
  private async applyEditorConfig(editor: FileEditor): Promise<void> {
    const rules = await requestEditorConfig(this.folder, this.path)
    if (this.editor === editor) editor.setIndent(indentSettings(rules))
  }

  setProblems(marks: readonly ProblemMark[]): void {
    this.editor?.setProblems(marks)
  }

  private scheduleOutline(): void {
    window.clearTimeout(this.outlineTimer)
    this.outlineTimer = window.setTimeout(() => this.notifyOutline(), 400)
  }

  /** The symbols as of the last debounced refresh: reading them never scans the file, so a caret move or a keystroke stays constant time. */
  outline(): OutlineItem[] {
    return this.symbols
  }

  private notifyOutline(): void {
    this.symbols = this.editor?.outline() ?? []
    this.hooks.outlineChanged(this)
  }

  get canEdit(): boolean {
    return this.status === 'ready' && !this.deleted && !this.readOnlyFile
  }

  /** The Changes toggle: shows the diff against main over the same editor buffer, or returns to the file. Edits are kept either way. */
  toggleChanges(): Promise<void> {
    this.toggling = this.toggling.then(() => this.flipChanges())
    return this.toggling
  }

  /** The Changes view shows the file next to main in two panes instead of one column. */
  get sideBySide(): boolean {
    return this.side !== null
  }

  async setSideBySide(on: boolean): Promise<void> {
    if (on === this.sideBySide) return
    if (!on) return this.closeSide()
    if (!this.changes) await this.toggleChanges()
    await this.openSide()
    this.hooks.changed(this)
  }

  private async openSide(): Promise<void> {
    const editor = this.editor
    if (!editor || !this.changes) return
    this.closeSide()
    const SideBySide = await this.module?.loadSideBySide()
    if (this.editor !== editor || !this.changes || this.side || !SideBySide) return
    editor.setVisible(false)
    this.side = new SideBySide(this.host, { base: this.baseText ?? '', text: editor.getText(), path: this.path, theme: this.hooks.theme() })
  }

  private closeSide(): void {
    if (!this.side) return
    this.side.destroy()
    this.side = null
    this.editor?.setVisible(true)
    this.hooks.changed(this)
  }

  private async flipChanges(): Promise<void> {
    const editor = this.editor
    if (!editor || this.deleted) return
    if (this.changes) {
      this.closeSide()
      editor.showFile()
      this.changes = false
      this.hooks.changed(this)
      return
    }
    const result = await api.fileAgainstBase(this.folder, this.path).catch((error: Error) => ({ ok: false as const, error: error.message }))
    if (!result.ok) {
      toast(result.error)
      return
    }
    if (result.reason === 'large') toast('The version on main is too large to compare, so everything shows as added.', 'info')
    this.baseText = result.base
    editor.showChanges(result.base)
    this.changes = true
    this.hooks.changed(this)
  }

  /** Lines added and removed against main for the status bar (none when the file matches main). */
  async refreshStat(): Promise<void> {
    if (!this.editor || this.deleted) return
    const result = await api.fileAgainstBase(this.folder, this.path).catch(() => null)
    if (!result?.ok || !this.editor) return
    if (result.reason === 'norepo') {
      this.noRepo = true
      this.stat = null
      this.hooks.changed(this)
      return
    }
    this.baseText = result.base
    this.newFile = result.base === null
    if (this.side) await this.openSide()
    await this.recomputeStat()
  }

  /** Counts against the text in the editor, so the numbers match the diff the Changes view shows. */
  private async recomputeStat(): Promise<void> {
    if (!this.editor || this.baseText === undefined) return
    const { diffStat } = await loadStatModule()
    if (!this.editor) return
    const stat = diffStat(this.baseText, this.editor.getText())
    const next = stat.added + stat.removed === 0 ? null : stat
    if (next?.added === this.stat?.added && next?.removed === this.stat?.removed) return
    this.stat = next
    this.hooks.changed(this)
  }

  async save(): Promise<SaveOutcome> {
    const editor = this.editor
    if (!editor || !this.dirty) return 'saved'
    const saved = editor.savePoint()
    const text = editor.getText()
    let result = await this.writeDisk(text, this.mtimeMs).catch((error: Error) => ({ ok: false as const, conflict: false as const, error: error.message }))
    // A touched-but-identical file (a build step, a sync tool) is not a conflict: take its new time and write again.
    if (!result.ok && result.conflict && (await this.adoptIdenticalDisk())) {
      result = await this.writeDisk(text, this.mtimeMs).catch((error: Error) => ({ ok: false as const, conflict: false as const, error: error.message }))
    }
    return this.afterWrite(result, text, saved)
  }

  /** True (and the new mtime is taken) when the file on disk has exactly the text this tab last saw. */
  private async adoptIdenticalDisk(): Promise<boolean> {
    const current = await this.readDisk().catch(() => null)
    if (!current?.ok || current.text !== this.savedText) return false
    this.mtimeMs = current.mtimeMs
    return true
  }

  private afterWrite(result: Awaited<ReturnType<FileDoc['writeDisk']>>, text: string, saved: () => void): SaveOutcome {
    if (result.ok) {
      this.mtimeMs = result.mtimeMs
      this.diskEncoding = this.encoding
      this.savedText = text
      saved()
      this.dirty = this.editor ? this.editor.isModified() : false
      this.conflict = false
      this.gone = false
      this.hooks.changed(this)
      void this.refreshStat()
      documentSaved(this.folder, this.path)
      return 'saved'
    }
    if (result.conflict) {
      this.conflict = true
      this.hooks.changed(this)
      return 'conflict'
    }
    toast(result.error)
    return 'failed'
  }

  /** "Keep mine": writes the buffer over whatever is on disk now. */
  async overwrite(): Promise<SaveOutcome> {
    const editor = this.editor
    if (!editor) return 'failed'
    const current = await this.readDisk().catch(() => null)
    if (!current?.ok && !(this.gone || /no longer exists/.test(current?.error ?? ''))) {
      toast(current?.error ?? 'Could not read the file on disk.')
      return 'failed'
    }
    const saved = editor.savePoint()
    const text = editor.getText()
    const result = await this.writeDisk(text, current?.ok ? current.mtimeMs : 0).catch((error: Error) => ({ ok: false as const, error: error.message }))
    return this.afterWrite(result, text, saved)
  }

  /** The three texts of a disk conflict, for a merge tool. Null when the disk version cannot be read as text. */
  async conflictSnapshot(): Promise<DiskConflict | null> {
    const editor = this.editor
    const result = await this.readDisk().catch(() => null)
    if (!editor || !result?.ok || result.text === null) return null
    const theirsMtime = result.mtimeMs
    return {
      folder: this.folder, path: this.path, mine: editor.getText(), theirs: result.text, base: this.savedText,
      resolve: (merged) => {
        if (this.destroyed || this.editor !== editor) return
        editor.setText(merged)
        editor.rebaseSaved(result.text)
        this.mtimeMs = theirsMtime
        this.savedText = result.text
        this.conflict = false
        this.dirty = editor.isModified()
        this.hooks.changed(this)
        this.notifyOutline()
      }
    }
  }

  /** "Reload theirs": takes the disk version and drops the buffer's edits. */
  async reload(): Promise<void> {
    const result = await this.readDisk().catch(() => null)
    if (!result?.ok || result.text === null || !this.editor) {
      toast(result?.ok === false ? result.error : 'Could not reload the file.')
      return
    }
    this.editor.setText(result.text)
    this.editor.markSaved()
    this.mtimeMs = result.mtimeMs
    this.savedText = result.text
    this.dirty = false
    this.conflict = false
    this.hooks.changed(this)
    this.notifyOutline()
    void this.refreshStat()
  }

  /** After a file watcher event: a clean buffer follows the disk quietly, an edited one raises the conflict bar. */
  async checkDisk(): Promise<void> {
    if (this.status !== 'ready' || this.deleted || !this.editor || this.truncated) return
    const result = await this.readDisk().catch(() => null)
    if (result && !result.ok && /no longer exists/.test(result.error)) {
      if (!this.gone) {
        this.gone = true
        if (this.dirty) this.conflict = true
        this.hooks.changed(this)
      }
      return
    }
    if (!result?.ok || result.text === null) return
    if (this.gone) {
      this.gone = false
      this.conflict = this.dirty
    }
    if (result.mtimeMs === this.mtimeMs) return
    if (result.text === this.savedText) {
      this.mtimeMs = result.mtimeMs
      this.hooks.changed(this)
      return
    }
    if (this.dirty) {
      if (!this.conflict) {
        this.conflict = true
        this.hooks.changed(this)
      }
      return
    }
    this.editor.setText(result.text)
    this.editor.markSaved()
    this.mtimeMs = result.mtimeMs
    this.savedText = result.text
    this.notifyOutline()
    void this.refreshStat()
    this.hooks.changed(this)
  }

  setPrefs(prefs: EditorPrefs): void {
    this.host.style.setProperty(FONT_VAR, `${prefs.fontSize}px`)
    this.editor?.setWrap(prefs.wrap)
  }

  setTheme(theme: EditorTheme): void {
    this.editor?.setTheme(theme)
  }

  show(visible: boolean): void {
    this.host.hidden = !visible
  }

  destroy(): void {
    this.destroyed = true
    this.hooks.closed(this)
    window.clearTimeout(this.outlineTimer)
    window.clearTimeout(this.statTimer)
    this.side?.destroy()
    this.side = null
    this.editor?.destroy()
    this.editor = null
    this.host.remove()
  }
}
