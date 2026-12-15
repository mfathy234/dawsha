import { checkoutTabsKey } from '../../shared/filesWorkspace'
import { api } from '../api'
import { saveSettings } from '../actions'
import { h, icon } from '../dom'
import { store } from '../state'
import { FileDoc } from './fileDoc'
import { marksForFile } from './problemMarks'
import { noteOpened } from './fileIndex'
import { closeTab, moveTab, openTab, pinTab } from './filesState'
import { ICONS } from '../icons'
import { openContextMenu } from '../components/contextMenu'
import { fileIcon } from './fileIcon'
import { confirmDialog } from '../components/dialogs'
import { toast } from '../components/toast'
import type { FilesContext } from './filesContext'
import type { FilesModel } from './filesModel'
import { baseName } from './filesUtil'
import type { DocSet } from './filesModel'
import { focusSnapshot, focusUnmoved } from './focusGuard'

export class FilesTabs {
  readonly el = h('div', { class: 'files-tabs', role: 'tablist', 'aria-label': 'Open files' })
  private readonly problemSignature = new WeakMap<FileDoc, string>()
  private dragging: string | null = null
  private readonly overflowButton = h('button', {
    class: 'files-tabs-overflow icon-btn', type: 'button', id: 'files-tabs-overflow', 'aria-haspopup': 'menu', 'aria-label': 'All open files', title: 'All open files', hidden: true,
    onClick: () => this.openOverflow()
  }, icon(ICONS.chevronDown))

  constructor(private readonly ctx: FilesContext) {
    new ResizeObserver(() => this.syncOverflow()).observe(this.el)
    this.el.addEventListener('dragover', (event) => this.onDragOver(event))
    this.el.addEventListener('drop', (event) => this.onDrop(event))
  }

  /** The overflow button shows only while the strip is wider than its box. */
  private syncOverflow(): void {
    const tabs = this.m.set?.tabs.length ?? 0
    const over = tabs > 1 && this.el.scrollWidth > this.el.clientWidth + 1
    if (this.overflowButton.hidden === !over) return
    this.overflowButton.hidden = !over
  }

  private openOverflow(): void {
    const set = this.m.set
    if (!set) return
    const box = this.overflowButton.getBoundingClientRect()
    openContextMenu({
      x: box.left, y: box.bottom, anchor: box, label: 'All open files', returnFocus: this.overflowButton,
      entries: [
        { heading: `${set.tabs.length} open files` },
        ...set.tabs.map((tab) => ({
          label: baseName(tab.path), detail: tab.path.includes('/') ? tab.path.slice(0, tab.path.lastIndexOf('/')) : undefined,
          current: tab.path === set.active, run: () => {
            this.activate(tab.path)
            this.el.querySelector<HTMLElement>(`.files-tab[data-path="${CSS.escape(tab.path)}"]`)?.scrollIntoView({ inline: 'nearest' })
          }
        }))
      ]
    })
  }

  private slotAt(event: DragEvent): number {
    const tabs = [...this.el.querySelectorAll<HTMLElement>('.files-tab')]
    for (let i = 0; i < tabs.length; i += 1) {
      const box = tabs[i].getBoundingClientRect()
      if (event.clientX < box.left + box.width / 2) return i
    }
    return tabs.length
  }

  private onDragOver(event: DragEvent): void {
    if (this.dragging === null) return
    event.preventDefault()
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
    const slot = this.slotAt(event)
    this.el.querySelectorAll('.drop-before').forEach((node) => node.classList.remove('drop-before'))
    this.el.classList.remove('drop-end')
    const tabs = this.el.querySelectorAll<HTMLElement>('.files-tab')
    if (slot >= tabs.length) this.el.classList.add('drop-end')
    else tabs[slot].classList.add('drop-before')
  }

  private onDrop(event: DragEvent): void {
    const path = this.dragging
    this.endDrag()
    const set = this.m.set
    if (path === null || !set) return
    event.preventDefault()
    const from = set.tabs.findIndex((tab) => tab.path === path)
    const slot = this.slotAt(event)
    const to = slot > from ? slot - 1 : slot
    if (from < 0 || to === from) return
    set.tabs = moveTab(set.tabs, path, to)
    this.persistTabs()
    this.renderTabs()
  }

  private endDrag(): void {
    this.dragging = null
    this.el.classList.remove('drop-end')
    this.el.querySelectorAll('.drop-before, .dragging').forEach((node) => node.classList.remove('drop-before', 'dragging'))
  }

  private get m(): FilesModel {
    return this.ctx.m
  }

  checkOpenDocs(paths: readonly string[] = []): void {
    const set = this.m.set
    if (!set) return
    for (const doc of set.docs.values()) if (paths.length === 0 || paths.includes(doc.path)) void doc.checkDisk()
  }

  docFor(path: string): FileDoc | null {
    const set = this.m.set
    if (!set) return null
    let doc = set.docs.get(path)
    if (!doc) {
      doc = new FileDoc(set.folder, path, this.ctx.docHooks, set.prefix)
      set.docs.set(path, doc)
      this.ctx.stage.el.append(doc.host)
    }
    return doc
  }

  protectedPaths(set: DocSet): Set<string> {
    return new Set([...set.docs.values()].filter((doc) => doc.dirty).map((doc) => doc.path))
  }

  /** Opens a file in a tab and loads it. Null when it could not be opened, such as when every tab has unsaved changes. */

  async openFile(path: string, options: { pin?: boolean; focus?: boolean; line?: number; column?: number } = {}): Promise<FileDoc | null> {
    if (this.m.deletionPending) return null
    const set = this.m.set
    if (!set) return null
    const result = openTab(set.tabs, path, options.pin === true, set.active, this.protectedPaths(set))
    if (!result) {
      toast('Close a tab first: too many files are open.', 'info')
      return null
    }
    const kept = new Set(result.tabs.map((tab) => tab.path))
    if (set.side) kept.add(set.side)
    for (const [known, doc] of set.docs) {
      if (kept.has(known) || doc.dirty) continue
      doc.destroy()
      set.docs.delete(known)
    }
    set.tabs = result.tabs
    set.active = path
    const doc = this.docFor(path)
    noteOpened(set.folder, path)
    this.persistTabs()
    this.ctx.explorer.setActive(path)
    if (options.line && doc && doc.previewing && doc.previewKind !== 'image') doc.setPreview(false)
    this.ctx.shell.renderAll()
    if (!doc) return null
    const asked = options.focus ? focusSnapshot() : null
    await this.loadActive(doc)
    if (this.m.set !== set || set.active !== path) return null
    if (options.line && doc.editor) doc.editor.reveal(doc.editor.posAt(options.line, options.column ?? 1))
    if (asked && focusUnmoved(asked)) doc.editor?.focus()
    return doc
  }

  async textOf(path: string): Promise<string | null> {
    const set = this.m.set
    const open = set?.docs.get(path)
    if (open?.editor && open.status === 'ready') return open.text()
    if (!set) return null
    const result = await api.projectFile(set.folder, path).catch(() => null)
    return result?.ok && result.text !== null ? result.text : null
  }

  syncProblems(): void {
    const set = this.m.set
    const doc = this.m.active()
    if (!set || !doc || doc.status !== 'ready') return
    const marks = marksForFile(this.ctx.panel.problemList(), set.prefix, doc.path)
    const signature = JSON.stringify(marks)
    if (this.problemSignature.get(doc) === signature) return
    this.problemSignature.set(doc, signature)
    doc.setProblems(marks)
  }

  async loadActive(doc: FileDoc): Promise<void> {
    await doc.ensureLoaded()
    this.ctx.shell.renderAll()
    if (doc === this.m.active()) void this.ctx.nav.refreshEngine()
  }

  pin(path: string): void {
    const set = this.m.set
    if (!set) return
    set.tabs = pinTab(set.tabs, path)
    this.persistTabs()
    this.renderTabs()
  }

  /** A rename or move in the tree: clean open files reopen at the new path, keeping their place and whether they were pinned or active. Files with unsaved changes stay put and show as deleted on disk. */
  async followMoves(moves: ReadonlyArray<{ from: string; to: string; kind: 'file' | 'folder' }>): Promise<void> {
    const set = this.m.set
    if (!set) return
    const target = (path: string): string | null => {
      for (const move of moves) {
        if (path === move.from) return move.to
        if (move.kind === 'folder' && path.startsWith(`${move.from}/`)) return `${move.to}${path.slice(move.from.length)}`
      }
      return null
    }
    const reopen = set.tabs.flatMap((tab) => {
      const next = target(tab.path)
      return next && !set.docs.get(tab.path)?.dirty ? [{ from: tab.path, to: next, pinned: tab.pinned, active: set.active === tab.path }] : []
    })
    for (const item of reopen) {
      await this.closeFile(item.from)
      await this.openFile(item.to, { pin: item.pinned, focus: false })
    }
    const active = reopen.find((item) => item.active)
    if (active && this.m.set === set) this.activate(active.to, false)
  }

  async closeFile(path: string): Promise<void> {
    const set = this.m.set
    if (!set) return
    const doc = set.docs.get(path)
    if (doc?.dirty) {
      const name = baseName(path)
      const confirmed = await confirmDialog({ title: `Close ${name}?`, body: `${path} has changes that are not saved. Closing it discards them.`, confirmLabel: `Discard changes to ${name}` })
      if (!confirmed) return
    }
    const next = closeTab(set.tabs, set.active, path)
    set.tabs = next.tabs
    set.active = next.active
    doc?.destroy()
    set.docs.delete(path)
    this.persistTabs()
    this.ctx.explorer.setActive(set.active)
    const active = this.m.active() ?? (set.active ? this.docFor(set.active) : null)
    this.ctx.shell.renderAll()
    if (active) await this.loadActive(active)
  }

  activate(path: string, focusEditor = true): void {
    const set = this.m.set
    if (!set || set.active === path) return
    set.active = path
    const doc = this.docFor(path)
    this.ctx.explorer.setActive(path)
    this.ctx.shell.renderAll()
    const asked = focusEditor ? focusSnapshot() : null
    if (doc) void this.loadActive(doc).then(() => (asked && this.m.set === set && set.active === path && focusUnmoved(asked) ? doc.editor?.focus() : undefined))
  }

  /** Opens a file in the second group. A file open in a tab moves there, because one file has one editor. */
  async openToSide(path: string): Promise<void> {
    const set = this.m.set
    if (!set || this.m.deletionPending) return
    if (set.side && set.side !== path) {
      if (!(await this.closeSide())) return
    }
    if (set.tabs.some((tab) => tab.path === path)) {
      const next = closeTab(set.tabs, set.active, path)
      set.tabs = next.tabs
      set.active = next.active
      this.persistTabs()
    }
    set.side = path
    const doc = this.docFor(path)
    if (!doc) return
    this.ctx.shell.renderAll()
    await doc.ensureLoaded()
    this.ctx.shell.renderAll()
    doc.editor?.focus()
    const main = set.active ? this.docFor(set.active) : null
    if (main) await this.loadActive(main)
  }

  /** Closes the second group; a file with unsaved changes is only closed once the person agrees. Resolves false when they keep it. */
  async closeSide(): Promise<boolean> {
    const set = this.m.set
    const path = set?.side
    if (!set || !path) return true
    const doc = set.docs.get(path)
    if (doc?.dirty) {
      const name = baseName(path)
      const confirmed = await confirmDialog({ title: `Close ${name}?`, body: `${path} has changes that are not saved. Closing it discards them.`, confirmLabel: `Discard changes to ${name}` })
      if (!confirmed) return false
    }
    set.side = null
    if (doc && !set.tabs.some((tab) => tab.path === path)) {
      doc.destroy()
      set.docs.delete(path)
    }
    this.ctx.shell.renderAll()
    return true
  }

  /** The file at the side takes the main place and the main file goes to the side. */
  async swapSide(): Promise<void> {
    const set = this.m.set
    if (!set?.side || !set.active) return
    const side = set.side
    const main = set.active
    set.side = null
    const closed = closeTab(set.tabs, set.active, main)
    set.tabs = closed.tabs
    set.side = main
    const opened = openTab(set.tabs, side, true, null, new Set())
    if (opened) set.tabs = opened.tabs
    set.active = side
    this.persistTabs()
    this.ctx.explorer.setActive(side)
    this.ctx.shell.renderAll()
  }

  persistTabs(set: DocSet | null = this.m.set): void {
    if (!set) return
    const filesTabs = { ...store.state.settings.filesTabs }
    const paths = set.tabs.map((tab) => tab.path)
    const key = checkoutTabsKey(set.projectId, set.folder)
    if (paths.length === 0) delete filesTabs[key]
    else filesTabs[key] = paths
    if (JSON.stringify(filesTabs) === JSON.stringify(store.state.settings.filesTabs)) return
    store.set((s) => ({ ...s, settings: { ...s.settings, filesTabs } }))
    void saveSettings({ filesTabs })
  }

  async closeMany(paths: readonly string[]): Promise<void> {
    for (const path of paths) await this.closeFile(path)
  }

  // Roving tabindex: the active tab is the one Tab stops on; Left/Right/Home/End move between tabs.
  onTabKey(event: KeyboardEvent): void {
    const set = this.m.set
    const current = (event.target as HTMLElement).closest<HTMLElement>('.files-tab')
    if (!set || !current || (event.target as HTMLElement).closest('.files-tab-close')) return
    const paths = set.tabs.map((tab) => tab.path)
    const at = paths.indexOf(current.dataset.path ?? '')
    if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      event.preventDefault()
      event.stopPropagation()
      const box = current.getBoundingClientRect()
      this.ctx.menus.openTabMenu(paths[at], box.left + 12, box.bottom, current)
      return
    }
    let next = at
    if (event.key === 'ArrowRight') next = (at + 1) % paths.length
    else if (event.key === 'ArrowLeft') next = (at - 1 + paths.length) % paths.length
    else if (event.key === 'Home') next = 0
    else if (event.key === 'End') next = paths.length - 1
    else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      this.activate(paths[at])
      return
    } else return
    event.preventDefault()
    event.stopPropagation()
    this.activate(paths[next], false)
    this.el.querySelector<HTMLElement>(`.files-tab[data-path="${CSS.escape(paths[next])}"]`)?.focus()
  }

  renderTabs(): void {
    const set = this.m.set
    this.el.hidden = !set || set.tabs.length === 0
    if (!set) return
    this.el.replaceChildren(...set.tabs.map((tab) => {
      const doc = set.docs.get(tab.path)
      const classes = ['files-tab']
      if (tab.path === set.active) classes.push('active')
      if (!tab.pinned) classes.push('preview')
      if (doc?.dirty) classes.push('dirty')
      const name = baseName(tab.path)
      return h('div', {
        class: classes.join(' '), role: 'tab', 'data-path': tab.path, draggable: 'true',
        onDragstart: (event: Event) => {
          this.dragging = tab.path
          const drag = event as DragEvent
          drag.dataTransfer?.setData('text/plain', tab.path)
          if (drag.dataTransfer) drag.dataTransfer.effectAllowed = 'move'
          ;(event.currentTarget as HTMLElement).classList.add('dragging')
        },
        onDragend: () => this.endDrag(),
        'aria-selected': String(tab.path === set.active), title: tab.path,
        tabindex: tab.path === set.active ? '0' : '-1',
        onClick: () => this.activate(tab.path), onDblclick: () => this.pin(tab.path),
        onContextmenu: (event: Event) => {
          event.preventDefault()
          const at = event as MouseEvent
          this.ctx.menus.openTabMenu(tab.path, at.clientX, at.clientY, event.currentTarget as HTMLElement)
        },
        onAuxclick: (event: Event) => {
          if ((event as MouseEvent).button === 1) void this.closeFile(tab.path)
        }
      },
      fileIcon(tab.path),
      h('span', { class: 'files-tab-name' }, name),
      doc?.dirty ? h('span', { class: 'files-dot', title: 'Unsaved changes', 'aria-label': 'Unsaved changes' }, '•') : null,
      h('button', { class: 'files-tab-close', type: 'button', 'aria-label': `Close ${name}`, title: `Close ${name}`, onClick: (event: Event) => {
        event.stopPropagation()
        void this.closeFile(tab.path)
      } }, icon('<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M18 6L6 18M6 6l12 12"/></svg>')))
    }), this.overflowButton)
    this.syncOverflow()
  }
}
