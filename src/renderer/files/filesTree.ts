import type { StatusLetter } from '../../shared/fileTree'
import { treeClickPins } from '../../shared/fileOpenMode'
import { treeShortcut, type FileActionId } from '../../shared/fileMenus'
import { entryNameError, joinPath, nameOf, parentOf, isInside } from '../../shared/entryName'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { fileIcon, folderIcon } from './fileIcon'
import { errorNote, skeletonRows } from './loadNote'
import { treeRowId } from './treeRowId'
import { ancestorsOf, treeKey } from './filesState'
import { TreeModel, type EntryKind, type ModelRow, type PatchChange } from './treeModel'
import { ROW_HEIGHT, rowWindow, scrollToRow } from './treeWindow'
import { actionTargets, clickSelection, extendSelection } from './treeSelect'
import { newEntryParent, siblingNames, stemEnd } from './treeNames'
import './filesExplorer.css'

const BADGE_TITLES: Record<string, string> = { M: 'Modified', A: 'Added', D: 'Deleted', U: 'New (untracked)', R: 'Renamed', C: 'Copied', T: 'Type changed', '!': 'Conflict' }
const NEW_KEY = '\u0000new'
const DRAG_TYPE = 'application/x-dawsha-tree'
const FALLBACK_VIEWPORT = 560

export interface TreeTarget {
  path: string
  kind: 'file' | 'folder'
  open: boolean
}

export interface TreeMove {
  from: string
  to: string
  kind: EntryKind
}

export type TreeEdit = { mode: 'new'; kind: EntryKind; parent: string } | { mode: 'rename'; path: string; kind: EntryKind }

export interface TreeHooks {
  /** A file was chosen: pin is true for a double click. focus moves the cursor into the editor (Enter). */
  open(path: string, pin: boolean, focus: boolean): void
  /** A key the menu shows (Alt+Enter, Shift+Alt+C, …) was pressed on a row. */
  action(id: FileActionId, target: TreeTarget): void
  /** Right click, the Menu key or Shift+F10 on a row: x and y are where the menu opens. */
  menu(target: TreeTarget, x: number, y: number, returnFocus: HTMLElement): void
  /** Retry after the folder could not be read. */
  retry(): void
  /** The name box was confirmed. Returns an error to show under the box, or null when it worked. */
  commit(edit: TreeEdit, name: string): Promise<string | null>
  /** Rows were dropped on a folder. */
  move(moves: TreeMove[]): void
  /** The Delete key on the cursor row or the selection. */
  remove(targets: Array<{ path: string; kind: EntryKind }>): void
}

export interface TreeData {
  files: string[]
  status: Map<string, StatusLetter>
  ignored?: string[]
  folders?: string[]
  note?: string
  truncated?: boolean
  ignoredMore?: number
}

const syntheticRow = (edit: Extract<TreeEdit, { mode: 'new' }>, depth: number): ModelRow => ({
  node: { name: '', path: NEW_KEY, kind: edit.kind, parent: edit.parent, status: null, ignored: false },
  depth, index: 0, size: 1
})

let liveTree: FilesTree | null = null

// F2 is also a global command (rename symbol). On a tree row it renames the file, so this runs ahead of the global key handler.
window.addEventListener('keydown', (event) => {
  if (event.key !== 'F2' || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return
  if (!liveTree || !(event.target instanceof Element) || event.target.closest('#files-tree') === null) return
  event.stopImmediatePropagation()
  if (liveTree.editing()) return
  event.preventDefault()
  liveTree.startRename()
}, true)

/** The folder tree: a sorted model drawn through a fixed-height virtual window, with keyboard, multi-select, inline names and drag to move. */
export class FilesTree {
  readonly el: HTMLElement
  readonly model = new TreeModel()
  private readonly list = h('div', { class: 'files-tree', id: 'files-tree', role: 'tree', tabindex: '0', 'aria-label': 'Project files', 'aria-multiselectable': 'true' })
  private readonly head = h('div', { class: 'files-tree-head' })
  private readonly inner = h('div', { class: 'files-tree-inner', role: 'presentation' })
  private readonly foot = h('div', { class: 'files-tree-foot' })
  private readonly els = new Map<string, HTMLElement>()
  private openFolders = new Set<string>()
  private rows: ModelRow[] = []
  private index = new Map<string, number>()
  private cursor: string | null = null
  private active: string | null = null
  private selected = new Set<string>()
  private anchor: string | null = null
  private filter = ''
  private visible: Set<string> | null = null
  private note = ''
  private skeleton = false
  private truncated = false
  private ignoredMore = 0
  private edit: TreeEdit | null = null
  private editEl: HTMLElement | null = null
  private editInput: HTMLInputElement | null = null
  private editError: HTMLElement | null = null
  private ending = false
  private frame = 0
  private dragging: Array<{ path: string; kind: EntryKind }> = []
  private dropEl: HTMLElement | null = null

  constructor(private readonly hooks: TreeHooks) {
    this.el = this.list
    liveTree = this
    this.list.append(this.head, this.inner, this.foot)
    this.list.addEventListener('keydown', (event) => this.onKey(event))
    this.list.addEventListener('click', (event) => this.onClick(event))
    this.list.addEventListener('contextmenu', (event) => this.onContext(event))
    this.list.addEventListener('dblclick', (event) => this.onClick(event, true))
    this.list.addEventListener('scroll', () => this.schedule(), { passive: true })
    this.list.addEventListener('dragstart', (event) => this.onDragStart(event))
    this.list.addEventListener('dragover', (event) => this.onDragOver(event))
    this.list.addEventListener('dragleave', (event) => this.onDragLeave(event))
    this.list.addEventListener('drop', (event) => this.onDrop(event))
    this.list.addEventListener('dragend', () => this.endDrag())
    if (typeof ResizeObserver !== 'undefined') new ResizeObserver(() => this.schedule()).observe(this.list)
  }

  setData(data: TreeData): void {
    this.model.load(data.files, data.status, data.ignored ?? [], data.folders ?? [])
    this.note = data.note ?? ''
    this.truncated = data.truncated === true
    this.ignoredMore = data.ignoredMore ?? 0
    this.skeleton = false
    this.refresh()
  }

  /** While loading the tree is inert; with replace the old rows give way to placeholder rows (another project or checkout). */
  setLoading(loading: boolean, replace = false): void {
    this.list.inert = loading
    this.list.setAttribute('aria-busy', String(loading))
    const skeleton = loading && replace
    if (skeleton === this.skeleton) return
    this.skeleton = skeleton
    this.refresh()
  }

  /** Returns the saved fold state of this project's tree, so switching projects keeps each tree as it was. */
  adoptFolders(folders: Set<string>): void {
    this.openFolders = folders
  }

  applyPatch(changes: readonly PatchChange[], showIgnored: boolean): void {
    if (this.model.patch(changes, showIgnored)) this.refresh()
  }

  setStatus(status: Map<string, StatusLetter>): void {
    this.model.setStatus(status)
    this.refresh()
  }

  /** A path that was just created here, shown at once instead of waiting for the file watcher. */
  addEntry(path: string, kind: EntryKind): void {
    for (const folder of ancestorsOf(path)) this.openFolders.add(folder)
    this.model.add(path, kind)
    this.cursor = path
    this.selected = new Set()
    this.refresh()
    this.scrollToCursor()
  }

  /** An entry that was renamed or moved: its row, its open folders, the cursor and the selection follow it. */
  noteMoved(from: string, to: string): void {
    const remap = (path: string): string => (isInside(from, path) ? `${to}${path.slice(from.length)}` : path)
    this.openFolders = this.remapSet(this.openFolders, remap)
    this.model.move(from, to)
    if (this.cursor) this.cursor = remap(this.cursor)
    if (this.active) this.active = remap(this.active)
    this.selected = new Set([...this.selected].map(remap))
    for (const folder of ancestorsOf(to)) this.openFolders.add(folder)
    this.refresh()
  }

  private remapSet(set: Set<string>, remap: (path: string) => string): Set<string> {
    const next = new Set([...set].map(remap))
    set.clear()
    for (const item of next) set.add(item)
    return set
  }

  /** Folders with nothing in them: git does not list them, so they are carried over a reload and checked on disk. */
  emptyFolders(): string[] {
    return this.model.folders().filter((folder) => this.model.childrenOf(folder).length === 0)
  }

  setActive(path: string | null): void {
    this.active = path
    if (path) this.reveal(path)
    else this.refresh()
  }

  /** Opens the folders above a file and puts the cursor on it. */
  reveal(path: string): void {
    for (const folder of ancestorsOf(path)) this.openFolders.add(folder)
    this.cursor = path
    this.refresh()
    this.scrollToCursor()
  }

  setFilter(text: string): void {
    if (text === this.filter) return
    this.filter = text
    this.refresh()
    this.list.scrollTop = 0
    this.draw()
  }

  filterText(): string {
    return this.filter
  }

  collapseAll(): void {
    this.openFolders.clear()
    this.refresh()
  }

  focus(): void {
    this.list.focus()
  }

  rowCount(): number {
    return this.rows.length
  }

  /** What an action on `path` applies to: the selection when the row is in it, otherwise the row alone. */
  targetsFor(path: string): Array<{ path: string; kind: EntryKind }> {
    return actionTargets(this.selected, path).flatMap((item) => {
      const entry = this.model.get(item)
      return entry ? [{ path: item, kind: entry.kind }] : []
    })
  }

  cursorPath(): string | null {
    return this.cursorRow()?.node.path ?? null
  }

  // Editing: the name box sits inside the tree, at the place the new entry will appear.
  startNew(kind: EntryKind, near: string | null = this.cursorPath()): void {
    this.cancelEdit()
    if (this.filter !== '') this.filter = ''
    const parent = newEntryParent(this.model, near)
    for (const folder of [...ancestorsOf(joinPath(parent, 'x')), parent]) if (folder !== '') this.openFolders.add(folder)
    this.edit = { mode: 'new', kind, parent }
    this.beginEdit('')
  }

  startRename(path: string | null = this.cursorPath()): void {
    const entry = path ? this.model.get(path) : undefined
    if (!entry) return
    this.cancelEdit()
    this.cursor = entry.path
    this.edit = { mode: 'rename', path: entry.path, kind: entry.kind }
    this.beginEdit(entry.name)
  }

  editing(): boolean {
    return this.edit !== null
  }

  cancelEdit(refocus = false): void {
    if (!this.edit) return
    this.endEdit()
    if (refocus) this.list.focus()
  }

  private beginEdit(initial: string): void {
    const input = h('input', { class: 'files-edit-input', type: 'text', value: initial, spellcheck: 'false', autocomplete: 'off', 'aria-label': this.edit?.mode === 'new' ? (this.edit.kind === 'folder' ? 'New folder name' : 'New file name') : 'New name' })
    const error = h('div', { class: 'files-edit-error', role: 'alert', hidden: true })
    this.editInput = input
    this.editError = error
    input.addEventListener('input', () => this.checkName())
    input.addEventListener('keydown', (event) => this.onEditKey(event))
    input.addEventListener('blur', () => void this.onEditBlur())
    input.addEventListener('click', (event) => event.stopPropagation())
    input.addEventListener('dblclick', (event) => event.stopPropagation())
    this.refresh()
    const key = this.edit?.mode === 'new' ? NEW_KEY : (this.edit as { path: string }).path
    const at = this.index.get(key)
    if (at !== undefined) {
      this.list.scrollTop = scrollToRow(at, this.list.scrollTop, this.viewport())
      this.draw()
    }
    input.focus()
    input.setSelectionRange(0, this.edit?.mode === 'rename' ? stemEnd(initial) : initial.length)
  }

  private currentName(): string {
    return this.editInput?.value ?? ''
  }

  private editFolder(): string {
    const edit = this.edit
    return !edit ? '' : edit.mode === 'new' ? edit.parent : parentOf(edit.path)
  }

  private nameProblem(name: string): string | null {
    const edit = this.edit
    if (!edit) return null
    return entryNameError(name, siblingNames(this.model, this.editFolder()), edit.mode === 'rename' ? nameOf(edit.path) : undefined)
  }

  private checkName(): boolean {
    const name = this.currentName()
    const problem = name === '' ? null : this.nameProblem(name)
    this.showError(problem)
    return problem === null && name !== ''
  }

  private showError(message: string | null): void {
    if (!this.editError || !this.editInput) return
    this.editError.hidden = message === null
    this.editError.textContent = message ?? ''
    this.editInput.setAttribute('aria-invalid', String(message !== null))
    if (message) this.editInput.setAttribute('aria-describedby', this.editError.id || (this.editError.id = 'files-edit-error'))
    else this.editInput.removeAttribute('aria-describedby')
  }

  private onEditKey(event: KeyboardEvent): void {
    event.stopPropagation()
    if (event.key === 'Escape') {
      event.preventDefault()
      this.cancelEdit(true)
    } else if (event.key === 'Enter') {
      event.preventDefault()
      void this.commitEdit()
    }
  }

  private async onEditBlur(): Promise<void> {
    if (this.ending || !this.edit) return
    const name = this.currentName()
    const unchanged = this.edit.mode === 'rename' && name === nameOf(this.edit.path)
    if (name === '' || unchanged || this.nameProblem(name)) this.endEdit()
    else await this.commitEdit(false)
  }

  private async commitEdit(refocus = true): Promise<void> {
    const edit = this.edit
    const name = this.currentName()
    if (!edit || this.ending) return
    if (edit.mode === 'rename' && name === nameOf(edit.path)) {
      this.cancelEdit(refocus)
      return
    }
    const problem = name === '' ? 'Enter a name.' : this.nameProblem(name)
    if (problem) {
      this.showError(problem)
      return
    }
    this.ending = true
    this.editInput?.setAttribute('readonly', '')
    const error = await this.hooks.commit(edit, name)
    this.ending = false
    if (this.edit !== edit) return
    if (error) {
      this.editInput?.removeAttribute('readonly')
      this.showError(error)
      this.editInput?.focus()
      return
    }
    this.endEdit()
    if (refocus) this.list.focus()
  }

  private endEdit(): void {
    const was = this.ending
    this.ending = true
    for (const [key, el] of this.els) if (el === this.editEl) this.els.delete(key)
    this.editEl?.remove()
    this.edit = null
    this.editEl = null
    this.editInput = null
    this.editError = null
    this.refresh()
    this.ending = was
  }

  // Drawing
  private isOpen = (path: string): boolean => this.openFolders.has(path)

  /** Builds the row list again (after a change to the data, the folds, the filter or the name box) and draws the window. */
  private refresh(): void {
    this.visible = this.model.visibleFor(this.filter)
    const rows = this.skeleton ? [] : this.model.rows(this.isOpen, this.visible)
    if (this.edit?.mode === 'new') {
      const parent = this.edit.parent
      const at = parent === '' ? -1 : rows.findIndex((row) => row.node.path === parent)
      const depth = parent === '' ? 0 : at >= 0 ? rows[at].depth + 1 : 0
      rows.splice(at + 1, 0, syntheticRow(this.edit, depth))
    }
    this.rows = rows
    this.index = new Map(rows.map((row, at) => [row.node.path, at]))
    if (this.cursor !== null && !this.index.has(this.cursor) && this.cursor !== NEW_KEY) this.cursor = this.active !== null && this.index.has(this.active) ? this.active : null
    this.draw()
  }

  private schedule(): void {
    if (this.frame) return
    this.frame = requestAnimationFrame(() => {
      this.frame = 0
      this.draw()
    })
  }

  private viewport(): number {
    return this.list.clientHeight || FALLBACK_VIEWPORT
  }

  private draw(): void {
    this.head.replaceChildren(...(this.note ? [errorNote("Couldn't read this folder.", () => this.hooks.retry(), this.note)] : []))
    if (this.skeleton) {
      this.inner.style.height = 'auto'
      this.inner.replaceChildren(skeletonRows('Loading files…'))
      this.els.clear()
      this.foot.replaceChildren()
      this.list.removeAttribute('aria-activedescendant')
      return
    }
    this.inner.style.height = `${this.rows.length * ROW_HEIGHT}px`
    const window = rowWindow(this.list.scrollTop, this.viewport(), this.rows.length)
    const wanted: HTMLElement[] = []
    const keep = new Set<string>()
    for (let at = window.first; at < window.last; at += 1) {
      const row = this.rows[at]
      const key = row.node.path
      keep.add(key)
      wanted.push(this.rowEl(row, at))
    }
    let changed = false
    for (const [key, el] of this.els) {
      if (keep.has(key)) continue
      this.els.delete(key)
      el.remove()
      changed = true
    }
    const present = new Set(this.inner.children)
    for (const el of wanted) if (!present.has(el)) changed = true
    if (this.inner.firstElementChild?.classList.contains('files-skeleton')) changed = true
    if (changed) {
      const was = this.ending
      const hadFocus = this.editInput !== null && document.activeElement === this.editInput
      this.ending = true
      this.inner.replaceChildren(...wanted)
      if (hadFocus) this.editInput?.focus({ preventScroll: true })
      this.ending = was
    }
    this.footer()
    const at = this.cursor === null ? undefined : this.index.get(this.cursor)
    if (at !== undefined && at >= window.first && at < window.last && this.cursor !== NEW_KEY) this.list.setAttribute('aria-activedescendant', treeRowId(this.cursor as string))
    else this.list.removeAttribute('aria-activedescendant')
  }

  private footer(): void {
    const lines: string[] = []
    if (this.truncated) lines.push('Showing the first files only. Use Go to file to find the rest.')
    if (this.ignoredMore > 0) lines.push(`${this.ignoredMore} more ignored files are not shown.`)
    if (this.rows.length === 0 && !this.skeleton && !this.note) lines.push(this.filter !== '' ? 'No files match.' : 'This project has no files.')
    this.foot.replaceChildren(...lines.map((line) => h('div', { class: 'files-empty' }, line)))
  }

  private rowEl(row: ModelRow, at: number): HTMLElement {
    const key = row.node.path
    if (key === NEW_KEY || (this.edit?.mode === 'rename' && this.edit.path === key)) return this.editRowEl(row, at)
    let el = this.els.get(key)
    if (!el) {
      el = h('div', { role: 'treeitem', id: treeRowId(key), 'data-path': key, 'data-kind': row.node.kind })
      this.els.set(key, el)
    }
    this.fill(el, row, at)
    return el
  }

  private editRowEl(row: ModelRow, at: number): HTMLElement {
    const key = row.node.path
    if (!this.editEl) {
      this.editEl = h('div', { class: 'files-row editing', role: 'treeitem', 'data-kind': row.node.kind })
      this.editEl.append(
        h('span', { class: 'files-twist none', 'aria-hidden': 'true' }),
        row.node.kind === 'folder' ? folderIcon(false) : fileIcon(this.edit?.mode === 'rename' ? key : 'x.txt'),
        this.editInput as HTMLElement,
        this.editError as HTMLElement
      )
    }
    this.els.set(key, this.editEl)
    this.editEl.setAttribute('aria-level', String(row.depth + 1))
    this.editEl.style.top = `${at * ROW_HEIGHT}px`
    this.editEl.style.paddingInlineStart = `${8 + row.depth * 14}px`
    return this.editEl
  }

  private fill(el: HTMLElement, row: ModelRow, at: number): void {
    const { node } = row
    const folder = node.kind === 'folder'
    const open = folder && (this.visible !== null || this.isOpen(node.path))
    const changed = folder ? this.model.changedIn(node.path) : 0
    const classes = ['files-row', folder ? 'folder' : 'file']
    if (node.path === this.active) classes.push('active')
    if (node.path === this.cursor) classes.push('cursor')
    if (this.selected.has(node.path)) classes.push('selected')
    if (node.status === 'D') classes.push('deleted')
    if (node.ignored) classes.push('ignored')
    const selected = this.selected.has(node.path) || (this.selected.size === 0 && node.path === this.active)
    const state = `${classes.join(' ')}|${at}|${row.depth}|${row.index}|${row.size}|${selected}|${open}`
    const sig = `${open}|${node.status ?? ''}|${changed}|${node.ignored}|${this.filter}`
    if (el.dataset.state === state && el.dataset.sig === sig) return
    el.dataset.state = state
    el.className = classes.join(' ')
    el.style.top = `${at * ROW_HEIGHT}px`
    el.style.paddingInlineStart = `${8 + row.depth * 14}px`
    el.draggable = true
    el.setAttribute('aria-level', String(row.depth + 1))
    el.setAttribute('aria-posinset', String(row.index + 1))
    el.setAttribute('aria-setsize', String(row.size))
    el.setAttribute('aria-selected', String(selected))
    if (folder) el.setAttribute('aria-expanded', String(open))
    else el.removeAttribute('aria-expanded')
    if (el.dataset.sig === sig) return
    el.dataset.sig = sig
    const letter = node.status
    el.replaceChildren(...[
      folder ? h('span', { class: `files-twist${open ? ' open' : ''}`, 'aria-hidden': 'true' }, icon(ICONS.chevronRight)) : h('span', { class: 'files-twist none', 'aria-hidden': 'true' }),
      folder ? folderIcon(open) : fileIcon(node.path),
      this.nameEl(node.name),
      folder
        ? (changed > 0 ? h('span', { class: 'files-count', title: `${changed} changed` }, String(changed)) : null)
        : (letter ? h('span', { class: `files-badge b-${letter === 'U' ? 'A' : letter}`, title: BADGE_TITLES[letter] ?? letter }, letter === 'U' ? 'A' : letter) : null)
    ].filter((child): child is HTMLElement => child !== null))
  }

  private nameEl(name: string): HTMLElement {
    const word = this.filter.trim().toLowerCase().split(/\s+/).filter(Boolean)[0]
    const at = word ? name.toLowerCase().indexOf(word) : -1
    if (!word || at < 0) return h('span', { class: 'files-name' }, name)
    return h('span', { class: 'files-name' }, name.slice(0, at), h('mark', { class: 'files-match' }, name.slice(at, at + word.length)), name.slice(at + word.length))
  }

  private cursorRow(): ModelRow | undefined {
    const at = this.cursor === null ? undefined : this.index.get(this.cursor)
    if (at !== undefined) return this.rows[at]
    const fallback = this.active === null ? undefined : this.index.get(this.active)
    return fallback === undefined ? undefined : this.rows[fallback]
  }

  private scrollToCursor(): void {
    const at = this.cursor === null ? undefined : this.index.get(this.cursor)
    if (at === undefined) return
    const top = scrollToRow(at, this.list.scrollTop, this.viewport())
    if (top === this.list.scrollTop && this.els.has(this.cursor as string)) return
    this.list.scrollTop = top
    this.draw()
  }

  /** Moves the cursor by touching only the two rows that change, never the whole list. */
  private setCursor(path: string): void {
    const before = this.cursor
    this.cursor = path
    this.scrollToCursor()
    for (const key of [before, path]) {
      if (key === null) continue
      const el = this.els.get(key)
      const at = this.index.get(key)
      if (el && at !== undefined) {
        el.classList.toggle('cursor', key === path)
        el.setAttribute('aria-selected', String(this.selected.has(key) || (this.selected.size === 0 && key === this.active)))
      }
    }
    this.list.setAttribute('aria-activedescendant', treeRowId(path))
  }

  private paintSelection(): void {
    for (const [key, el] of this.els) {
      el.classList.toggle('selected', this.selected.has(key))
      el.setAttribute('aria-selected', String(this.selected.has(key) || (this.selected.size === 0 && key === this.active)))
    }
  }

  private targetOf(path: string): TreeTarget | null {
    const entry = this.model.get(path)
    return entry ? { path, kind: entry.kind, open: entry.kind === 'folder' && this.isOpen(path) } : null
  }

  toggleFolder(path: string): void {
    this.toggle(path, !this.isOpen(path))
  }

  private toggle(path: string, open: boolean): void {
    if (open) this.openFolders.add(path)
    else this.openFolders.delete(path)
    this.refresh()
  }

  private onClick(event: Event, pin = false): void {
    const mouse = event as MouseEvent
    const row = (event.target as HTMLElement).closest<HTMLElement>('.files-row')
    const path = row?.dataset.path
    if (!row || !path || row.classList.contains('editing')) return
    const ctrl = mouse.ctrlKey || mouse.metaKey
    const order = this.rows.map((entry) => entry.node.path)
    if (!pin && (mouse.shiftKey || (ctrl && row.dataset.kind === 'folder'))) {
      const next = clickSelection({ selected: this.selected, anchor: this.anchor ?? this.cursor }, order, path, { ctrl, shift: mouse.shiftKey })
      this.selected = new Set(next.selected)
      this.anchor = next.anchor
      this.cursor = path
      this.list.focus()
      this.paintSelection()
      this.setCursor(path)
      return
    }
    if (!pin && ctrl) {
      const next = clickSelection({ selected: this.selected, anchor: this.anchor }, order, path, { ctrl: true, shift: false })
      this.selected = new Set(next.selected)
      this.anchor = next.anchor
      this.list.focus()
      this.paintSelection()
      this.setCursor(path)
      if (this.selected.has(path)) this.hooks.open(path, treeClickPins(mouse), false)
      return
    }
    this.selected = new Set()
    this.anchor = path
    this.cursor = path
    if (row.dataset.kind === 'folder') {
      this.list.focus()
      if (pin || mouse.detail > 1) {
        this.paintSelection()
        return
      }
      this.toggle(path, !this.isOpen(path))
      return
    }
    this.list.focus()
    this.paintSelection()
    this.setCursor(path)
    this.hooks.open(path, pin || treeClickPins(mouse), false)
  }

  private onContext(event: MouseEvent): void {
    const path = (event.target as HTMLElement).closest<HTMLElement>('.files-row')?.dataset.path
    const target = path ? this.targetOf(path) : null
    if (!path || !target) return
    event.preventDefault()
    if (!this.selected.has(path)) this.selected = new Set()
    this.paintSelection()
    this.setCursor(path)
    this.hooks.menu(target, event.clientX, event.clientY, this.list)
  }

  private menuFromKeyboard(): void {
    const row = this.cursorRow()
    const target = row ? this.targetOf(row.node.path) : null
    const el = row ? this.els.get(row.node.path) : null
    if (!target || !el) return
    const box = el.getBoundingClientRect()
    this.hooks.menu(target, box.left + 24, box.bottom, this.list)
  }

  private onKey(event: KeyboardEvent): void {
    if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      event.preventDefault()
      event.stopPropagation()
      this.menuFromKeyboard()
      return
    }
    const current = this.cursorRow()
    if (event.key === 'F2' && current) {
      event.preventDefault()
      event.stopPropagation()
      this.startRename(current.node.path)
      return
    }
    if (event.key === 'Delete' && current && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault()
      event.stopPropagation()
      this.hooks.remove(this.targetsFor(current.node.path))
      return
    }
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'a') {
      event.preventDefault()
      event.stopPropagation()
      this.selected = new Set(this.rows.map((row) => row.node.path))
      this.paintSelection()
      return
    }
    if (event.key === 'Escape' && this.selected.size > 0) {
      event.preventDefault()
      event.stopPropagation()
      this.selected = new Set()
      this.paintSelection()
      return
    }
    const shortcut = treeShortcut(event)
    const target = shortcut && current ? this.targetOf(current.node.path) : null
    if (shortcut && target) {
      event.preventDefault()
      event.stopPropagation()
      this.hooks.action(shortcut, target)
      return
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return
    const index = current ? this.rows.indexOf(current) : 0
    const result = treeKey(this.rows, index, event.key, this.isOpen)
    if (!result) return
    event.preventDefault()
    event.stopPropagation()
    if (result.kind === 'move') {
      const path = this.rows[result.index].node.path
      if (event.shiftKey && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
        const next = extendSelection({ selected: this.selected, anchor: this.anchor ?? current?.node.path ?? path }, this.rows.map((row) => row.node.path), path)
        this.selected = new Set(next.selected)
        this.anchor = next.anchor
      } else if (this.selected.size > 0) {
        this.selected = new Set()
        this.anchor = path
      } else this.anchor = path
      this.setCursor(path)
      this.paintSelection()
    } else if (result.kind === 'toggle') this.toggle(result.path, result.open)
    else this.hooks.open(result.path, event.key === 'Enter', event.key === 'Enter')
  }

  // Drag and drop
  private onDragStart(event: DragEvent): void {
    const path = (event.target as HTMLElement).closest<HTMLElement>('.files-row')?.dataset.path
    if (!path || !event.dataTransfer || this.edit) {
      event.preventDefault()
      return
    }
    this.dragging = this.targetsFor(path)
    event.dataTransfer.effectAllowed = 'move'
    event.dataTransfer.setData(DRAG_TYPE, JSON.stringify(this.dragging.map((item) => item.path)))
    event.dataTransfer.setData('text/plain', this.dragging.map((item) => item.path).join('\n'))
  }

  private dropFolder(event: DragEvent): { folder: string; el: HTMLElement | null } {
    const row = (event.target as HTMLElement).closest<HTMLElement>('.files-row')
    const path = row?.dataset.path
    if (!row || !path) return { folder: '', el: null }
    const entry = this.model.get(path)
    if (!entry) return { folder: '', el: null }
    if (entry.kind === 'folder') return { folder: path, el: row }
    const parent = parentOf(path)
    return { folder: parent, el: parent === '' ? null : this.els.get(parent) ?? null }
  }

  private movesInto(folder: string): TreeMove[] {
    return this.dragging.flatMap((item) => {
      if (parentOf(item.path) === folder) return []
      if (item.kind === 'folder' && isInside(item.path, folder)) return []
      const to = joinPath(folder, nameOf(item.path))
      return this.model.has(to) ? [] : [{ from: item.path, to, kind: item.kind }]
    })
  }

  private onDragOver(event: DragEvent): void {
    if (this.dragging.length === 0) return
    const { folder, el } = this.dropFolder(event)
    if (this.movesInto(folder).length === 0) {
      this.clearDrop()
      return
    }
    event.preventDefault()
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
    if (el === this.dropEl) return
    this.clearDrop()
    this.dropEl = el
    if (el) el.classList.add('drop')
    else this.list.classList.add('drop-root')
  }

  private onDragLeave(event: DragEvent): void {
    if (event.relatedTarget instanceof Node && this.list.contains(event.relatedTarget)) return
    this.clearDrop()
  }

  private clearDrop(): void {
    this.dropEl?.classList.remove('drop')
    this.dropEl = null
    this.list.classList.remove('drop-root')
  }

  private onDrop(event: DragEvent): void {
    if (this.dragging.length === 0) return
    event.preventDefault()
    const { folder } = this.dropFolder(event)
    const moves = this.movesInto(folder)
    this.endDrag()
    if (moves.length === 0) return
    if (folder !== '') {
      this.openFolders.add(folder)
      this.refresh()
    }
    this.hooks.move(moves)
  }

  private endDrag(): void {
    this.dragging = []
    this.clearDrop()
  }
}
