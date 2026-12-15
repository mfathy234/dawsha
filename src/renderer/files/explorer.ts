import type { SectionId } from '../../shared/filesLayout'
import { openContextMenu } from '../components/contextMenu'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { worktreeCountText } from '../../shared/filesWorkspace'
import { foldRows, type UntrackedFolder } from '../../shared/gitIgnore'
import { fileIcon } from './fileIcon'
import { newFolderRow, toggleFolderOpen } from './newFolders'
import { filesLayout, updateLayout } from './filesPrefs'
import { FilesTree, type TreeHooks } from './filesTree'
import { EXPLORER_ICONS } from './explorerIcons'
import type { TreeActionContext } from './treeActionRegistry'
import { errorNote, loadingNote } from './loadNote'
import { SearchPanel, type SearchHooks } from './searchPanel'
import { ReviewPanel, type ReviewHooks } from './reviewPanel'
import type { SideView } from './sideViewRegistry'

export type LoadStatus = 'loading' | 'error' | 'ready'

export type ExplorerMode = 'files' | 'search' | 'review' | (string & {})

export interface ChangeRow {
  path: string
  letter: string
}

export interface OpenRow {
  path: string
  sessions: string[]
}

export interface ExplorerHooks {
  tree: TreeHooks
  search: SearchHooks
  review: ReviewHooks
  /** Registered views that get a tab after Files, Search and Review. */
  sideViews?: readonly SideView[]
  goToFile(): void
  /** The project button (projects first) or the worktrees button (worktrees first) was used. */
  openLocation(button: HTMLElement, worktreesFirst: boolean): void
  /** The branch button was used. */
  openBranches(button: HTMLElement): void
  /** Add to .gitignore on a folded folder of new files. */
  ignoreFolder(folder: UntrackedFolder): void
  hide(): void
  retryChanges(): void
  retryOpen(): void
  rowMenu(path: string, x: number, y: number, returnFocus: HTMLElement): void
  openRow(path: string, pin: boolean): void
  /** What a registered tree action may use, for the checkout shown now. */
  treeActions(): TreeActionContext
  showIgnored(): boolean
  setShowIgnored(on: boolean): void
  refresh(): void
}

const PANEL_LEFT = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/></svg>'

const BADGE_TITLES: Record<string, string> = { M: 'Modified', A: 'Added', D: 'Deleted', U: 'New (untracked)', R: 'Renamed', C: 'Copied', T: 'Type changed', '!': 'Conflict' }

const split = (path: string): { name: string; folder: string } => {
  const cut = path.lastIndexOf('/')
  return { name: path.slice(cut + 1), folder: cut < 0 ? '' : path.slice(0, cut) }
}

/** The left column: the location button, the Files | Search | Review modes, and the foldable Changes / Open in sessions / tree sections. */
export class Explorer {
  readonly el = h('div', { class: 'files-tree-col' })
  readonly tree: FilesTree
  readonly search: SearchPanel
  readonly review: ReviewPanel
  private mode: ExplorerMode = 'files'
  private readonly modeListeners: Array<(mode: ExplorerMode) => void> = []
  private filterTimer = 0
  private ignoredButton: HTMLButtonElement | null = null
  private active: string | null = null
  private changes: ChangeRow[] = []
  private newFolders: readonly UntrackedFolder[] = []
  private open: OpenRow[] = []
  private readonly projectLine = h('span', { class: 'files-loc-project' }, 'No project')
  private readonly branchLineEl = h('span', { class: 'files-loc-branch' })
  private readonly worktreeCount = h('span', { class: 'files-loc-count' })
  private readonly location = h('button', { class: 'files-location', type: 'button', id: 'files-location', 'aria-haspopup': 'menu', 'aria-expanded': 'false', 'aria-label': 'Project and checkout' },
    icon(ICONS.folder), h('span', { class: 'files-loc-text' }, this.projectLine), icon(ICONS.chevronDown))
  private readonly branchButton = h('button', { class: 'files-branch', type: 'button', id: 'files-branch', 'aria-haspopup': 'menu', 'aria-expanded': 'false', title: 'Switch branch', hidden: true },
    icon(ICONS.branch), this.branchLineEl, icon(ICONS.chevronDown))
  private readonly worktreesButton = h('button', { class: 'files-worktrees', type: 'button', id: 'files-worktrees', 'aria-haspopup': 'menu', 'aria-expanded': 'false', hidden: true },
    icon(ICONS.layout), this.worktreeCount)
  private readonly hideButton = h('button', { class: 'icon-btn files-hide-explorer', type: 'button', id: 'files-explorer-hide', 'aria-label': 'Hide the file explorer', title: 'Hide the file explorer (Ctrl+Alt+E)', onClick: () => this.hooks.hide() }, icon(PANEL_LEFT))
  private readonly modesRow = h('div', { class: 'files-modes-row' })
  private readonly modes: readonly string[]
  private readonly sideViews: readonly SideView[]
  private readonly tabs: HTMLButtonElement[]
  private readonly tablist: HTMLElement
  private changesStatus: LoadStatus = 'ready'
  private openStatus: LoadStatus = 'ready'
  private readonly goTo = h('button', { class: 'files-goto', type: 'button', id: 'files-goto', onClick: () => this.hooks.goToFile() },
    icon(ICONS.search), h('span', { class: 'files-goto-text' }, 'Go to file…'), h('span', { class: 'files-goto-keys' }, 'Ctrl+P'))
  private readonly changesBody = h('div', { class: 'files-sec-body', id: 'files-changes-list' })
  private readonly openBody = h('div', { class: 'files-sec-body', id: 'files-open-list' })
  private readonly treeTitle = h('span', { class: 'files-sec-title' }, 'Files')
  private readonly sections: Record<SectionId, { root: HTMLElement; head: HTMLButtonElement; count: HTMLElement }>
  private readonly filesPane = h('div', { class: 'files-pane files-pane-files', role: 'tabpanel', 'aria-labelledby': 'files-mode-files' })
  private reviewCount = 0
  private readonly moreButton = h('button', { class: 'files-mode files-mode-more', type: 'button', id: 'files-modes-more', hidden: true, 'aria-haspopup': 'menu', 'aria-label': 'More views', onClick: () => this.openMore() }, 'More')
  private overflowed: ExplorerMode[] = []

  constructor(private readonly hooks: ExplorerHooks) {
    this.sideViews = hooks.sideViews ?? []
    this.modes = ['files', 'search', 'review', ...this.sideViews.map((view) => view.id)]
    this.tabs = this.modes.map((mode) => h('button', {
      class: 'files-mode', type: 'button', role: 'tab', id: `files-mode-${mode}`, 'aria-selected': 'false', tabindex: '-1', onClick: () => this.setMode(mode)
    }))
    this.tablist = h('div', { class: 'files-modes', role: 'tablist', 'aria-label': 'Explorer' }, ...this.tabs)
    this.modesRow.append(this.tablist, this.hideButton)
    this.tree = new FilesTree(hooks.tree)
    this.search = new SearchPanel(hooks.search)
    this.review = new ReviewPanel(hooks.review)
    this.search.el.setAttribute('role', 'tabpanel')
    this.search.el.setAttribute('aria-labelledby', 'files-mode-search')
    this.review.el.setAttribute('role', 'tabpanel')
    this.review.el.setAttribute('aria-labelledby', 'files-mode-review')
    for (const view of this.sideViews) {
      view.el.setAttribute('role', 'tabpanel')
      view.el.setAttribute('aria-labelledby', `files-mode-${view.id}`)
    }
    this.sections = {
      changes: this.section('changes', 'Changes', this.changesBody),
      open: this.section('open', 'Open in sessions', this.openBody),
      tree: this.section('tree', '', this.tree.el, this.treeTitle)
    }
    this.sections.tree.root.querySelector('.files-sec-bar')?.append(this.treeActions())
    this.sections.tree.root.querySelector('.files-sec-box')?.prepend(this.filterBox())
    this.filesPane.append(this.goTo, this.sections.tree.root, this.sections.changes.root, this.sections.open.root)
    this.location.addEventListener('click', () => hooks.openLocation(this.location, false))
    this.branchButton.addEventListener('click', () => hooks.openBranches(this.branchButton))
    this.worktreesButton.addEventListener('click', () => hooks.openLocation(this.worktreesButton, true))
    this.tablist.addEventListener('keydown', (event) => this.onTabKey(event))
    this.modesRow.className = 'files-modes-row files-modes-row-hidden'
    this.el.append(h('div', { class: 'files-loc' }, this.location, h('div', { class: 'files-branch-row' }, this.branchButton, this.worktreesButton)), this.modesRow, this.filesPane, this.search.el, this.review.el, ...this.sideViews.map((view) => view.el))
    this.renderTabs()
    this.renderChanges()
    this.renderOpen()
    this.applyMode()
  }

  private actionButton(label: string, svg: string, run: () => void, pressed?: boolean): HTMLButtonElement {
    const button = h('button', { class: 'icon-btn', type: 'button', 'aria-label': label, title: label, onClick: run }, icon(svg))
    if (pressed !== undefined) button.setAttribute('aria-pressed', String(pressed))
    return button
  }

  private treeActions(): HTMLElement {
    const ignored = this.actionButton('Show ignored files', EXPLORER_ICONS.showIgnored, () => {
      const on = !this.hooks.showIgnored()
      ignored.setAttribute('aria-pressed', String(on))
      this.hooks.setShowIgnored(on)
    }, this.hooks.showIgnored())
    ignored.id = 'files-show-ignored'
    this.ignoredButton = ignored
    const buttons = [
      this.actionButton('New file', EXPLORER_ICONS.newFile, () => this.tree.startNew('file')),
      this.actionButton('New folder', EXPLORER_ICONS.newFolder, () => this.tree.startNew('folder')),
      this.actionButton('Refresh', EXPLORER_ICONS.refresh, () => this.hooks.refresh()),
      this.actionButton('Collapse all folders', EXPLORER_ICONS.collapseAll, () => this.tree.collapseAll()),
      ignored
    ]
    buttons[0].id = 'files-new-file'
    buttons[1].id = 'files-new-folder'
    buttons[3].id = 'files-collapse-all'
    return h('div', { class: 'files-sec-actions' }, ...buttons)
  }

  private filterBox(): HTMLElement {
    const input = h('input', { class: 'files-filter-input', id: 'files-filter', type: 'search', placeholder: 'Filter files', 'aria-label': 'Filter files', autocomplete: 'off', spellcheck: 'false' })
    input.addEventListener('input', () => {
      window.clearTimeout(this.filterTimer)
      this.filterTimer = window.setTimeout(() => this.tree.setFilter(input.value), 150)
    })
    input.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && input.value !== '') {
        event.preventDefault()
        event.stopPropagation()
        window.clearTimeout(this.filterTimer)
        input.value = ''
        this.tree.setFilter('')
      } else if (event.key === 'ArrowDown') {
        event.preventDefault()
        this.tree.focus()
      }
    })
    return h('div', { class: 'files-filter' }, input)
  }

  /** Keeps the Show ignored button in step with the saved setting (it changes with the layout). */
  syncShowIgnored(): void {
    this.ignoredButton?.setAttribute('aria-pressed', String(this.hooks.showIgnored()))
  }

  private section(id: SectionId, title: string, body: HTMLElement, titleEl?: HTMLElement): { root: HTMLElement; head: HTMLButtonElement; count: HTMLElement } {
    const count = h('span', { class: 'files-sec-count' })
    const head = h('button', { class: 'files-sec-head', type: 'button', id: `files-sec-${id}`, 'aria-controls': `files-sec-body-${id}`, onClick: () => this.fold(id) },
      icon(ICONS.chevronRight), titleEl ?? h('span', { class: 'files-sec-title' }, title), count)
    body.id = body.id || `files-sec-body-${id}`
    const wrap = h('div', { class: 'files-sec-box', id: `files-sec-body-${id}` }, body)
    const root = h('section', { class: 'files-sec', 'data-section': id }, h('div', { class: 'files-sec-bar' }, head), wrap)
    this.syncFold(id, head, wrap)
    return { root, head, count }
  }

  private syncFold(id: SectionId, head: HTMLElement, wrap: HTMLElement): void {
    const open = filesLayout().sections[id]
    head.setAttribute('aria-expanded', String(open))
    wrap.hidden = !open
  }

  private fold(id: SectionId): void {
    updateLayout((layout) => ({ ...layout, sections: { ...layout.sections, [id]: !layout.sections[id] } }))
    const { head } = this.sections[id]
    this.syncFold(id, head, (head.parentElement as HTMLElement).nextElementSibling as HTMLElement)
  }

  /** `worktrees` is how many checkouts the project has; the worktrees button shows from two. */
  setLocation(project: string, branch: string, worktrees: number, title: string): void {
    const many = worktrees > 1
    this.projectLine.textContent = project || 'No project'
    this.branchLineEl.textContent = branch
    this.worktreeCount.textContent = many ? String(worktrees) : ''
    this.branchButton.hidden = branch === ''
    this.worktreesButton.hidden = branch === '' || !many
    this.branchButton.title = branch ? `Switch branch. Now on ${branch}` : 'Switch branch'
    this.branchButton.setAttribute('aria-label', `Switch branch. Now on ${branch}`)
    this.worktreesButton.title = worktreeCountText(worktrees)
    this.worktreesButton.setAttribute('aria-label', worktreeCountText(worktrees))
    this.location.title = title
  }

  setLocationOpen(open: boolean, button: HTMLElement | null = null): void {
    for (const control of [this.location, this.branchButton, this.worktreesButton]) control.setAttribute('aria-expanded', String(open && (button === null || control === button)))
  }

  /** The branch button, which anchors the branch menu (and the palette's Switch branch command). */
  branchesAnchor(): HTMLElement {
    return this.branchButton.hidden ? this.location : this.branchButton
  }

  /** The worktrees button, or the project button when there is only one checkout; anchors the worktree menu (Ctrl+Alt+W and the palette command). */
  branchAnchor(): HTMLElement {
    return this.worktreesButton.hidden ? this.location : this.worktreesButton
  }

  focusLocation(): void {
    this.location.focus()
  }

  setChangesStatus(status: LoadStatus): void {
    if (status === this.changesStatus) return
    this.changesStatus = status
    this.renderChanges()
  }

  setOpenStatus(status: LoadStatus): void {
    if (status === this.openStatus) return
    this.openStatus = status
    this.renderOpen()
  }

  setTreeTitle(name: string): void {
    this.treeTitle.textContent = name || 'Files'
  }

  setActive(path: string | null): void {
    this.active = path
    this.tree.setActive(path)
    for (const row of this.el.querySelectorAll<HTMLElement>('.files-flat')) row.classList.toggle('active', row.dataset.path === path)
  }

  setChanges(rows: ChangeRow[]): void {
    this.changes = rows
    this.reviewCount = rows.length
    this.renderChanges()
    this.renderTabs()
  }

  /** Folders of new files that may fold into one row in Changes (and in Review). */
  setNewFolders(folders: readonly UntrackedFolder[]): void {
    this.newFolders = folders
    this.renderChanges()
  }

  private changeRow(row: ChangeRow): HTMLElement {
    return this.flat(row.path, h('span', { class: `files-badge b-${row.letter === 'U' ? 'A' : row.letter}`, title: BADGE_TITLES[row.letter] ?? row.letter }, row.letter === 'U' ? 'A' : row.letter))
  }

  private changeItems(): HTMLElement[] {
    const hooks = { toggle: (path: string) => { toggleFolderOpen(path); this.renderChanges() }, ignore: (folder: UntrackedFolder) => this.hooks.ignoreFolder(folder) }
    return foldRows(this.changes, this.newFolders).map((item) => item.kind === 'file'
      ? this.changeRow(item.row)
      : newFolderRow(item.folder, hooks, item.rows.map((row) => this.changeRow(row))))
  }

  setOpenInSessions(rows: OpenRow[]): void {
    this.open = rows
    this.renderOpen()
  }

  currentMode(): ExplorerMode {
    return this.mode
  }

  /** Called after every mode change, including the ones the Explorer makes itself. */
  onModeChange(listener: (mode: ExplorerMode) => void): void {
    this.modeListeners.push(listener)
  }

  /** The modes in order with the names an activity rail shows. */
  modeInfo(): ReadonlyArray<{ id: ExplorerMode; label: string }> {
    return [{ id: 'files', label: 'Explorer' }, { id: 'search', label: 'Search' }, { id: 'review', label: 'Source control' }, ...this.sideViews.map((view) => ({ id: view.id, label: view.label }))]
  }

  setMode(mode: ExplorerMode, focus = true): void {
    this.mode = mode
    this.applyMode()
    this.renderTabs()
    for (const listener of this.modeListeners) listener(mode)
    if (!focus) return
    if (mode === 'search') this.search.focus()
    else if (mode === 'review') this.review.focus()
  }

  private applyMode(): void {
    this.filesPane.hidden = this.mode !== 'files'
    this.search.el.hidden = this.mode !== 'search'
    this.review.el.hidden = this.mode !== 'review'
    for (const view of this.sideViews) {
      const shown = this.mode === view.id
      view.el.hidden = !shown
      view.activate(shown)
    }
  }

  private renderTabs(): void {
    const labels = ['Files', 'Search', this.reviewCount > 0 ? `Review ${this.reviewCount}` : 'Review', ...this.sideViews.map((view) => view.label)]
    this.tabs.forEach((tab, index) => {
      const selected = this.modes[index] === this.mode
      tab.textContent = labels[index]
      tab.setAttribute('aria-selected', String(selected))
      tab.tabIndex = selected ? 0 : -1
    })
    this.layoutTabs()
  }

  /** Tabs that do not fit the row move into a More menu. When the selected one cannot fit, the More button wears its name. */
  private layoutTabs(): void {
    const room = this.tablist.clientWidth
    if (room === 0) return
    const selected = this.modes.indexOf(this.mode)
    const gap = 2
    const reset = (): void => {
      for (const tab of this.tabs) tab.hidden = false
      this.moreButton.hidden = false
      this.moreButton.textContent = 'More'
      this.moreButton.setAttribute('aria-selected', 'false')
      this.moreButton.setAttribute('aria-label', 'More views')
      this.moreButton.title = ''
    }
    this.tablist.classList.remove('compact')
    reset()
    let natural = this.tabs.map((tab) => tab.offsetWidth)
    if (natural.reduce((sum, width) => sum + width + gap, 4) <= room) {
      this.moreButton.hidden = true
      this.overflowed = []
      return
    }
    this.tablist.classList.add('compact')
    natural = this.tabs.map((tab) => tab.offsetWidth)
    const label = selected >= 3 ? (this.tabs[selected].textContent ?? '') : ''
    const fixed = natural.slice(0, 3).reduce((sum, width) => sum + width + gap, 4)
    const width = (text: string): number => this.measureMore(text)
    const shown = new Set<number>([0, 1, 2])
    let used = fixed + width('More') + gap
    if (selected >= 3 && used - width('More') + width(label) + natural[selected] + gap <= room) {
      // everything fits with the selected view as its own tab
      shown.add(selected)
      used += natural[selected] + gap
    }
    for (let index = 3; index < this.tabs.length; index++) {
      if (shown.has(index)) continue
      if (used + natural[index] + gap > room) break
      shown.add(index)
      used += natural[index] + gap
    }
    this.tabs.forEach((tab, index) => { tab.hidden = !shown.has(index) })
    this.overflowed = this.modes.filter((_mode, index) => !shown.has(index))
    const room4More = room - (fixed + [...shown].filter((index) => index >= 3).reduce((sum, index) => sum + natural[index] + gap, 0)) - gap
    const wanted = selected >= 3 && !shown.has(selected) ? label : 'More'
    const text = width(wanted) <= room4More ? wanted : width('More') <= room4More ? 'More' : '…'
    this.moreButton.textContent = text
    this.moreButton.setAttribute('aria-label', selected >= 3 && !shown.has(selected) ? `More views, ${label} is selected` : 'More views')
    this.moreButton.title = selected >= 3 && !shown.has(selected) ? label : 'More views'
    if (selected >= 3 && !shown.has(selected)) this.moreButton.setAttribute('aria-selected', 'true')
  }

  private measureMore(label: string): number {
    const before = this.moreButton.textContent
    this.moreButton.textContent = label
    const width = this.moreButton.offsetWidth
    this.moreButton.textContent = before
    return width
  }

  private openMore(): void {
    const labels = this.tabs.map((tab) => tab.textContent ?? '')
    openContextMenu({
      label: 'More views',
      x: 0,
      y: 0,
      anchor: this.moreButton.getBoundingClientRect(),
      returnFocus: this.moreButton,
      entries: this.overflowed.map((mode) => ({ label: labels[this.modes.indexOf(mode)], run: () => this.setMode(mode) }))
    })
  }

  private onTabKey(event: KeyboardEvent): void {
    const count = this.modes.length
    const at = this.modes.indexOf(this.mode)
    const next = event.key === 'ArrowRight' ? (at + 1) % count : event.key === 'ArrowLeft' ? (at + count - 1) % count : -1
    if (next < 0) return
    event.preventDefault()
    this.setMode(this.modes[next], false)
    this.tabs[next].focus()
  }

  private flat(path: string, trailing: HTMLElement | null, menu = true): HTMLElement {
    const { name, folder } = split(path)
    const row = h('button', { class: `files-flat${path === this.active ? ' active' : ''}`, type: 'button', 'data-path': path, title: path,
      onClick: (event: Event) => this.hooks.openRow(path, (event as MouseEvent).ctrlKey || (event as MouseEvent).metaKey),
      onDblclick: () => this.hooks.openRow(path, true) },
    fileIcon(path), h('span', { class: 'files-flat-name' }, name), folder ? h('span', { class: 'files-flat-dir' }, folder) : null, trailing)
    if (menu) row.addEventListener('contextmenu', (event) => {
      event.preventDefault()
      this.hooks.rowMenu(path, event.clientX, event.clientY, row)
    })
    return row
  }

  private renderChanges(): void {
    this.sections.changes.count.textContent = this.changes.length > 0 ? String(this.changes.length) : ''
    this.sections.changes.head.setAttribute('aria-label', `Changes, ${this.changes.length}`)
    this.changesBody.setAttribute('aria-busy', String(this.changesStatus === 'loading'))
    if (this.changesStatus === 'loading' && this.changes.length === 0 && this.changesBody.querySelector('.files-loading')) return
    this.changesBody.replaceChildren(...(this.changesStatus === 'loading' && this.changes.length === 0
      ? [loadingNote('Loading changes…')]
      : this.changesStatus === 'error' && this.changes.length === 0
        ? [errorNote("Couldn't read the changes.", () => this.hooks.retryChanges())]
        : this.changes.length === 0
      ? [h('div', { class: 'files-empty' }, 'Nothing has changed yet.')]
      : this.changeItems()))
  }

  private renderOpen(): void {
    this.sections.open.count.textContent = this.open.length > 0 ? String(this.open.length) : ''
    this.sections.open.head.setAttribute('aria-label', `Open in sessions, ${this.open.length}`)
    this.openBody.setAttribute('aria-busy', String(this.openStatus === 'loading'))
    if (this.openStatus === 'loading' && this.open.length === 0 && this.openBody.querySelector('.files-loading')) return
    this.openBody.replaceChildren(...(this.openStatus === 'loading' && this.open.length === 0
      ? [loadingNote('Looking at your sessions…')]
      : this.openStatus === 'error' && this.open.length === 0
        ? [errorNote("Couldn't read the session records.", () => this.hooks.retryOpen())]
        : this.open.length === 0
      ? [h('div', { class: 'files-empty' }, 'No open session has edited a file yet.')]
      : this.open.map((row) => this.flat(row.path, h('span', { class: 'files-flat-who', title: row.sessions.join(', ') }, row.sessions.length > 1 ? `${row.sessions[0]} +${row.sessions.length - 1}` : row.sessions[0] ?? '')))))
  }

  focus(): void {
    this.tree.focus()
  }
}
