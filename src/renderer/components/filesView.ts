import { onPathsMoved } from '../files/treeAction'
import { normalizeFolder } from '../../shared/folderKey'
import { branchName, checkoutTabsKey } from '../../shared/filesWorkspace'
import { EXPLORER_WIDTH, INSPECTOR_WIDTH, type EditorPrefs } from '../../shared/filesLayout'
import type { LinkedRepo } from '../../shared/linkedRepos'
import { api } from '../api'
import { focusPane, showView } from '../actions'
import { derivePanes } from '../derive'
import { onDraftsChange } from '../reviewDrafts'
import { h } from '../dom'
import { backToSessionButton } from './backToSession'
import { onThemeChange } from '../themeManager'
import { paneById, projectById, store, type AppState } from '../state'
import { FileDoc, type DocHooks } from '../files/fileDoc'
import { CodeNavigator } from '../files/navigation'
import { CodeTools } from '../files/codeTools'
import type { ToolsHost } from '../files/toolsHost'
import { openTarget } from '../files/problemMarks'
import { filesTarget, onFilesCommand, type FilesCommand, onFilesRequest, onFilesSearchRequest, setCurrentTarget, setDirtyProvider, takeFilesRequest, type FilesReturn, type FilesTarget } from '../files/filesActions'
import { FilesBar } from '../files/filesBar'
import { LatestGate } from '../files/asyncGuard'
import { BottomPanel } from '../files/bottomPanel'
import { PreviewPane } from '../files/previewPane'
import { diagramHasIncludes } from '../../shared/diagramDependencies'
import { editorPrefs, filesLayout, updateLayout } from '../files/filesPrefs'
import { ActivityRail, RAIL_ICONS } from '../files/activityRail'
import { createSplitter } from '../files/splitter'
import { SideGroup } from '../files/sideGroup'
import { toast } from './toast'
import { RunCommandsPanel } from './runCommandsPanel'
import './filesView.css'
import './filesTools.css'
import { FilesModel } from '../files/filesModel'
import type { FilesContext } from '../files/filesContext'
import { FilesTabs } from '../files/filesTabs'
import { FilesReview } from '../files/filesReview'
import { FilesMenus } from '../files/filesMenus'
import { FileActions } from '../files/filesFileActions'
import { FilesStatus } from '../files/filesStatus'
import { FilesStage } from '../files/filesStage'
import { FilesInspector } from '../files/filesInspector'
import { FilesTreeHost, createExplorer } from '../files/filesTreeHost'
import { emitEditorChange } from '../files/editorHooks'
import { createPanels, type PanelHost } from '../files/panelRegistry'
import { createSideViews, type SideView, type SideViewHost } from '../files/sideViewRegistry'
import '../files/features'
import { loadEditorModule } from '../files/editorLoader'
import { ServerNotice } from '../files/lsp/serverNotice'
import { lspApi } from '../files/lsp/lspApi'
import { lspStore } from '../files/lsp/lspStore'
import { setFileOpener } from '../files/fileOpener'
import { attachDebug, type DebugAttachment } from '../files/debug/attach'
import { themeKind, folderTail, type CheckoutsRefresh } from '../files/filesUtil'

const WATCH_DEBOUNCE_MS = 150
const EDITOR_WARM_MS = 1500

export class FilesViewComponent {
  readonly el = h('main', { class: 'files-view', id: 'files-view', 'aria-label': 'Files' })
  private readonly m = new FilesModel()
  private readonly ctx = {} as FilesContext
  private watching = false
  private watchTimer: number | undefined
  private readonly lastSignature = new WeakMap<FileDoc, string>()
  private readonly checkoutGate = new LatestGate()
  private readonly activationGate = new LatestGate()
  // The session Files was opened from: the header offers the way back to it.
  private returnTo: FilesReturn | null = null
  private debug!: DebugAttachment
  private readonly backButton = backToSessionButton('', () => this.goBack(), 'files-return')
  private readonly header = h('div', { class: 'files-return-bar', hidden: true }, this.backButton)
  private readonly editors = h('div', { class: 'files-editors' })
  private readonly body = h('div', { class: 'files-body' })
  private readonly notices = new ServerNotice(lspStore, lspApi, () => this.m.target?.folder ?? null, 'files-lsp-notices')
  private warmed = false
  private stopLsp: (() => void) | null = null
  private readonly rail = new ActivityRail((id) => this.pickRail(id))
  private stopMoves: (() => void) | null = null
  private sideViewIcons = new Map<string, string>()
  private sideViews: readonly SideView[] = []

  constructor() {
    const ctx = this.ctx
    ctx.m = this.m
    ctx.el = this.el
    ctx.shell = this
    ctx.header = this.header
    ctx.main = h('div', { class: 'files-main' })
    ctx.docHooks = this.hooks
    ctx.runPanel = new RunCommandsPanel()
    ctx.tabs = new FilesTabs(ctx)
    ctx.review = new FilesReview(ctx)
    ctx.menus = new FilesMenus(ctx)
    ctx.actions = new FileActions(ctx)
    ctx.status = new FilesStatus(ctx)
    ctx.stage = new FilesStage(ctx)
    ctx.inspector = new FilesInspector(ctx)
    ctx.tree = new FilesTreeHost(ctx)
    ctx.group = new SideGroup({ close: () => void ctx.tabs.closeSide(), swap: () => void ctx.tabs.swapSide(), changed: () => ctx.shell.renderAll(), say: (text) => ctx.status.setFlash(text) })
    const panelHost: PanelHost = {
      folder: () => this.m.target?.folder ?? null,
      open: (path, line) => this.openChecked(path, line),
      send: (text, anchor) => ctx.menus.sendProblems(text, anchor),
      sessions: () => ctx.menus.liveSessions(),
      sendElement: (paneId, text, imagePath) => ctx.menus.sendPageElement(paneId, text, imagePath),
      editor: () => this.m.active()?.editor ?? null,
      activePath: () => this.m.active()?.path ?? null
    }
    const sideHost: SideViewHost = {
      folder: () => this.m.target?.folder ?? null,
      prefix: () => this.m.set?.prefix ?? '',
      activePath: () => this.m.active()?.path ?? null,
      openAt: (path, line) => void ctx.tabs.openFile(path, { pin: true, focus: true, line }),
      say: (text) => ctx.status.setFlash(text),
      editor: () => this.m.active()?.editor ?? null,
      activeDoc: () => this.m.active() ?? null
    }
    ctx.panel = new BottomPanel(ctx.runPanel, () => {
      // the panel reports while it is built, before the status bar below exists
      if (ctx.status === undefined || ctx.stage === undefined) return
      ctx.status.renderStatus()
      ctx.tabs.syncProblems()
    }, {
      open: (path, line, column) => this.openChecked(path, line, column),
      send: (text, anchor) => ctx.menus.sendProblems(text, anchor)
    }, createPanels(panelHost))
    const sideViews = createSideViews(sideHost)
    this.sideViews = sideViews
    this.sideViewIcons = new Map(sideViews.map((view) => [view.id, view.icon ?? RAIL_ICONS.fallback]))
    ctx.explorer = createExplorer(ctx, sideViews)
    this.rail.setItems([
      { id: 'files', label: 'Explorer', icon: RAIL_ICONS.files },
      { id: 'search', label: 'Search', icon: RAIL_ICONS.search },
      { id: 'review', label: 'Source control', icon: RAIL_ICONS.review },
      ...sideViews.map((view) => ({ id: view.id, label: view.label, icon: this.sideViewIcons.get(view.id) ?? RAIL_ICONS.fallback }))
    ])
    this.debug = attachDebug({
      folder: () => this.m.target?.folder ?? null,
      prefix: () => this.m.set?.prefix ?? '',
      visible: () => this.m.visible,
      openAt: (path, line) => void ctx.tabs.openFile(path, { pin: true, focus: true, line }),
      showPanel: (id) => ctx.panel.show(id),
      showDebugView: () => ctx.explorer.setMode('debug', false),
      say: (text) => ctx.status.setFlash(text),
      active: () => {
        const doc = this.m.active()
        return doc?.editor ? { path: doc.path, line: doc.editor.cursor().line } : null
      }
    })
    ctx.nav = new CodeNavigator({
      folder: () => this.m.target?.folder ?? null,
      prefix: () => this.m.set?.prefix ?? '',
      active: () => this.m.active(),
      open: (path) => this.ctx.tabs.openFile(path, { pin: false }),
      say: (text) => this.ctx.status.setFlash(text),
      warn: (text) => toast(text),
      changed: () => {
        this.ctx.stage.renderBar()
        this.ctx.status.renderStatus()
      },
      dark: () => themeKind() === 'dark',
      overlay: () => this.ctx.main,
      text: (path) => this.ctx.tabs.textOf(path),
      openBeside: (path, line, column) => this.openBeside(path, line, column)
    })
    ctx.tools = new CodeTools(this.toolsHost())
    ctx.bar = new FilesBar({
      showFile: () => void this.showFileMode(),
      showChanges: () => void this.toggleChanges(),
      setPreview: (on) => this.setPreview(on),
      send: (anchor) => this.ctx.menus.openSendMenu(anchor),
      more: (anchor) => this.ctx.menus.openMoreMenu(anchor),
      toggleInspector: () => this.ctx.inspector.toggleInspector(),
      toggleExplorer: () => this.ctx.inspector.toggleExplorer(),
      back: () => void this.ctx.nav.back(),
      forward: () => void this.ctx.nav.forward(),
      symbol: () => this.ctx.nav.openSymbolPicker(),
      setSideBySide: (on) => void this.m.active()?.setSideBySide(on),
      revealFolder: (path) => this.revealFolder(path)
    })
    ctx.preview = new PreviewPane({
      openBrowser: () => void this.ctx.actions.openActiveInBrowser(),
      openLink: (url) => void api.openExternal(url),
      source: (line) => {
        this.setPreview(false)
        const editor = this.m.active()?.editor
        if (line && editor) editor.reveal(editor.posAt(line, 1))
      }
    })
    ctx.stage.mount()
    this.editors.append(ctx.stage.el, ctx.group.el)
    ctx.inspector.mount()
    ctx.main.append(this.header, ctx.tabs.el, ctx.bar.el, ctx.stage.conflict, this.notices.el, this.debug.floating, this.editors, ctx.panel.el, ctx.status.el)
    this.explorerSplitter = createSplitter({
      label: 'Resize the explorer', name: 'explorer', min: EXPLORER_WIDTH.min, max: EXPLORER_WIDTH.max, fallback: EXPLORER_WIDTH.fallback, grows: 'right',
      get: () => filesLayout().widths.explorer, apply: (width) => this.el.style.setProperty('--explorer-width', `${width}px`),
      commit: (width) => updateLayout((layout) => ({ ...layout, widths: { ...layout.widths, explorer: width } }))
    })
    this.inspectorSplitter = createSplitter({
      label: 'Resize the outline', name: 'inspector', min: INSPECTOR_WIDTH.min, max: INSPECTOR_WIDTH.max, fallback: INSPECTOR_WIDTH.fallback, grows: 'left',
      get: () => filesLayout().widths.inspector, apply: (width) => this.el.style.setProperty('--inspector-width', `${width}px`),
      commit: (width) => updateLayout((layout) => ({ ...layout, widths: { ...layout.widths, inspector: width } }))
    })
    this.applyWidths()
    this.body.append(this.rail.el, ctx.explorer.el, this.explorerSplitter, ctx.main, this.inspectorSplitter, ctx.inspector.view.el)
    this.el.append(this.debug.bar, this.body)
    const savedRail = filesLayout().rail
    if (this.rail.has(savedRail)) ctx.explorer.setMode(savedRail, false)
    ctx.explorer.onModeChange((mode) => {
      if (this.rail.has(mode)) updateLayout((layout) => (layout.rail === mode ? layout : { ...layout, rail: mode }))
      this.syncRail()
    })
    this.notices.attach()
    this.stopLsp = lspStore.subscribe((event) => {
      if (event.kind !== 'state') return
      this.ctx.status.renderStatus()
    })
    setFileOpener((folder, path, line, column) => {
      if (folder !== this.m.target?.folder) return
      void this.ctx.tabs.openFile(path, { pin: false, focus: true, line, column })
    })
    this.stopMoves = onPathsMoved((moves) => void this.ctx.tabs.followMoves(moves))
    this.syncRail()
    this.el.addEventListener('keydown', (event) => this.onKey(event))
    ctx.tabs.el.addEventListener('keydown', (event) => ctx.tabs.onTabKey(event))
    api.onFilesChanged((key, paths) => this.onDiskChange(key, paths))
    api.onFilesWatchFailed((key) => {
      if (!this.m.target || normalizeFolder(this.m.target.folder) !== key) return
      this.m.watchFailed = true
      ctx.status.renderLiveNote()
    })
    onThemeChange(() => {
      for (const set of this.m.sets.values()) for (const doc of set.docs.values()) doc.setTheme(themeKind())
    })
    onFilesRequest(() => this.takeRequest())
    onDraftsChange(() => { if (this.m.visible) ctx.review.renderReview() })
    onFilesSearchRequest(() => {
      if (!this.m.visible) return
      if (!filesLayout().explorer.open) ctx.inspector.toggleExplorer()
      ctx.explorer.setMode('search')
      this.syncRail()
    })
    onFilesCommand((command) => this.runCommand(command))
    setDirtyProvider(() => [...this.m.sets.values()].flatMap((set) => [...set.docs.values()].filter((doc) => doc.dirty).map((doc) => doc.path)))
  }

  private explorerSplitter!: HTMLElement
  private inspectorSplitter!: HTMLElement

  private applyWidths(): void {
    const { widths } = filesLayout()
    this.el.style.setProperty('--explorer-width', `${widths.explorer}px`)
    this.el.style.setProperty('--inspector-width', `${widths.inspector}px`)
  }

  /** A rail button: show that view in the left column, opening the column if it was closed; the open view's button closes the column. */
  private pickRail(id: string): void {
    const open = filesLayout().explorer.open
    if (open && this.ctx.explorer.currentMode() === id) {
      this.ctx.inspector.toggleExplorer()
      this.syncRail()
      return
    }
    if (!open) this.ctx.inspector.toggleExplorer()
    this.ctx.explorer.setMode(id)
    updateLayout((layout) => ({ ...layout, rail: id }))
    this.syncRail()
  }

  /** Marks the rail button of the view in the left column. */
  syncRail(): void {
    this.rail.setActive(this.ctx.explorer.currentMode(), filesLayout().explorer.open)
  }

  openFile(path: string, options: { pin?: boolean; focus?: boolean; line?: number; column?: number } = {}): Promise<FileDoc | null> {
    return this.ctx.tabs.openFile(path, options)
  }

  private openChecked(path: string, line: number, column?: number): void {
    const target = openTarget(this.m.set?.prefix ?? '', path, line, column)
    void this.openFile(target.path, { pin: true, focus: true, line: target.line, column: target.column })
  }

  update(state: AppState): void {
    const visible = state.view === 'files'
    if (visible && !this.m.visible) this.show(state)
    else if (!visible && this.m.visible) this.hide()
    if (visible) this.renderLocation()
  }

  readonly hooks: DocHooks = {
    theme: themeKind,
    prefs: editorPrefs,
    changed: (doc) => this.docChanged(doc),
    edited: (doc) => this.ctx.tabs.pin(doc.path),
    cursor: (doc) => this.cursorMoved(doc),
    outlineChanged: (doc) => {
      if (doc !== this.m.active()) return
      this.ctx.inspector.renderOutline()
      this.ctx.stage.renderBar()
    },
    goto: (doc, pos) => this.ctx.nav.ctrlClick(doc, pos),
    hover: (doc, pos) => this.ctx.tools.hover(doc, pos),
    closed: (doc) => {
      this.debug.docClosed(doc)
      this.lastSignature.delete(doc)
    }
  }

  /** Once Files has been open a moment, the editor loads while the person looks around, so the first file opens at once. */
  private warmEditor(): void {
    if (this.warmed) return
    this.warmed = true
    window.setTimeout(() => {
      if (this.m.visible) void loadEditorModule().catch(() => undefined)
    }, EDITOR_WARM_MS)
  }

  async show(state: AppState): Promise<void> {
    this.m.visible = true
    this.debug.setVisible(true)
    for (const view of this.sideViews) view.setVisible?.(true)
    this.warmEditor()
    if (this.m.deletionPending) return
    const request = takeFilesRequest()
    this.setReturn(request?.returnTo ?? focusedReturn(state))
    const target = request ?? filesTarget(state)
    if (!target) {
      this.m.target = null
      this.m.set = null
      this.renderAll()
      return
    }
    if (!await this.activateTarget(target)) return
    if (request?.path) void this.ctx.tabs.openFile(request.path, { pin: request.pin, focus: true, line: request.line })
    if (request?.review) this.ctx.explorer.setMode('review')
    void this.ctx.inspector.refreshTouches()
  }

  hide(): void {
    this.m.visible = false
    this.debug.setVisible(false)
    for (const view of this.sideViews) view.setVisible?.(false)
    this.setReturn(null)
    this.ctx.explorer.tree.setLoading(false)
    this.ctx.runPanel.setTarget(null)
    this.ctx.panel.refresh()
    window.clearTimeout(this.watchTimer)
    this.ctx.nav.stop()
    this.checkoutGate.cancel()
    this.activationGate.cancel()
    this.ctx.tree.cancel()
    this.ctx.inspector.cancel()
    this.m.pending = null
    if (this.m.target && this.watching) void api.unwatchFiles(this.m.target.folder)
    this.watching = false
    setCurrentTarget(null)
  }

  /** Shows the way back to the session Files was opened from, while that session is still open. */
  setReturn(returnTo: FilesReturn | null): void {
    this.returnTo = returnTo && paneById(store.state, returnTo.paneId) ? returnTo : null
    this.backButton.hidden = this.returnTo === null
    this.header.hidden = this.returnTo === null
    if (!this.returnTo) return
    this.backButton.querySelector('span[dir="auto"]')!.textContent = `Back to ${this.returnTo.label}`
    this.backButton.title = `Back to the ${this.returnTo.label} session`
  }

  goBack(): void {
    const paneId = this.returnTo?.paneId
    this.setReturn(null)
    if (paneId && paneById(store.state, paneId)) focusPane(paneId)
    else showView('grid')
  }

  async takeRequest(): Promise<void> {
    if (!this.m.visible || this.m.deletionPending) return
    const request = takeFilesRequest()
    if (!request) return
    this.setReturn(request.returnTo ?? this.returnTo ?? focusedReturn(store.state))
    if (!this.m.target || normalizeFolder(this.m.target.folder) !== normalizeFolder(request.folder) || this.m.target.projectId !== request.projectId) {
      if (!await this.activateTarget(request)) return
    }
    if (request.path) void this.ctx.tabs.openFile(request.path, { pin: request.pin, focus: true, line: request.line })
    if (request.review) this.ctx.explorer.setMode('review')
  }

  async activateTarget(requested: FilesTarget): Promise<boolean> {
    if (this.m.deletionPending) return false
    const ticket = this.activationGate.begin()
    this.m.pending = requested
    const requestedKey = checkoutTabsKey(requested.projectId, requested.folder)
    const replace = this.m.loadedKey !== requestedKey
    this.ctx.explorer.tree.setLoading(true, replace)
    if (replace) {
      this.ctx.explorer.setChanges([])
      this.ctx.explorer.setOpenInSessions([])
      this.ctx.explorer.setChangesStatus('loading')
      this.ctx.explorer.setOpenStatus('loading')
      this.m.touchesLoaded = false
    }
    const metadata = await api.filesWorkspaces(requested.projectId, requested.folder).catch(() => ({ ok: false as const, error: 'Could not open this checkout.' }))
    if (!ticket.current() || !this.m.visible || this.m.deletionPending) return false
    if (!metadata.ok) {
      this.m.pending = null
      this.ctx.explorer.tree.setLoading(false)
      this.ctx.explorer.setChangesStatus('ready')
      this.ctx.explorer.setOpenStatus('ready')
      toast(metadata.error)
      void this.refreshCheckouts()
      return false
    }
    const target = { ...requested, folder: metadata.folder }
    if (this.m.target && this.watching && normalizeFolder(this.m.target.folder) !== normalizeFolder(target.folder)) {
      void api.unwatchFiles(this.m.target.folder)
      this.watching = false
    }
    const same = this.m.target !== null && normalizeFolder(this.m.target.folder) === normalizeFolder(target.folder)
    this.m.target = target
    this.m.isGit = metadata.git
    this.ctx.runPanel.setTarget(target)
    this.ctx.panel.refresh()
    this.debug.setFolder(target.folder)
    for (const view of this.sideViews) view.folderChanged?.()
    setCurrentTarget(target)
    const key = checkoutTabsKey(target.projectId, target.folder)
    let set = this.m.sets.get(key)
    if (!set) {
      const saved = store.state.settings.filesTabs[key] ?? []
      set = {
        projectId: target.projectId, folder: target.folder, docs: new Map(), tabs: saved.map((path) => ({ path, pinned: true })), active: saved[0] ?? null,
        openFolders: new Set(), side: null, prefix: '', review: { viewed: new Set(), note: '', current: null, scope: 'checkout', groups: null }
      }
      this.m.sets.set(key, set)
    }
    this.m.set = set
    void this.refreshCheckouts()
    this.ctx.explorer.tree.adoptFolders(set.openFolders)
    if (!this.watching) {
      this.watching = true
      void api.watchFiles(target.folder)
    }
    if (!same) {
      this.ctx.explorer.search.reset()
      this.m.statusFiles = []
    }
    this.m.touches = new Map()
    this.m.watchFailed = false
    this.ctx.status.renderLiveNote()
    // Files may have changed while the view was away, so open tabs look at the disk again once the tree is in.
    const treeReady = this.ctx.tree.loadTree()
    this.renderAll()
    const active = this.m.active()
    if (active) void this.ctx.tabs.loadActive(active)
    await treeReady
    if (!ticket.current() || !this.m.visible) return false
    this.m.loadedKey = requestedKey
    this.m.pending = null
    this.ctx.explorer.tree.setLoading(false)
    void this.ctx.tabs.checkOpenDocs()
    return true
  }

  switchProject(projectId: string): void {
    const project = projectById(store.state, projectId)
    if (!project || !this.m.visible) return
    void this.activateTarget({ projectId, folder: project.folder }).then((active) => {
      if (active) void this.ctx.inspector.refreshTouches()
    })
  }

  switchCheckout(folder: string): void {
    const checkout = this.m.checkouts.find((entry) => normalizeFolder(entry.folder) === normalizeFolder(folder) && !entry.unavailable)
    if (!checkout || !this.m.target || !this.m.visible) return
    void this.activateTarget({ projectId: this.m.target.projectId, folder: checkout.folder }).then((active) => {
      if (active) void this.ctx.inspector.refreshTouches()
    })
  }

  openLinked(repo: LinkedRepo): void {
    if (repo.projectId === null || !this.m.visible) return
    void this.activateTarget({ projectId: repo.projectId, folder: repo.folder }).then((active) => {
      if (active) void this.ctx.inspector.refreshTouches()
    })
  }

  async refreshCheckouts(): Promise<CheckoutsRefresh> {
    const target = this.m.target
    if (!target) return 'stale'
    const ticket = this.checkoutGate.begin()
    const result = await api.filesWorkspaces(target.projectId).catch(() => ({ ok: false as const, error: 'Could not refresh checkouts.' }))
    if (!ticket.current() || this.m.target !== target) return 'stale'
    if (!result.ok) return 'failed'
    this.m.checkouts = result.checkouts
    this.m.isGit = result.git
    if (!this.m.checkouts.some((entry) => normalizeFolder(entry.folder) === normalizeFolder(target.folder))) {
      this.m.checkouts.push({ folder: target.folder, branch: '', head: '', detached: false, unavailable: true, main: false })
    }
    this.renderLocation()
    this.ctx.status.renderStatus()
    return 'ok'
  }

  renderLocation(): void {
    const target = this.m.target
    const project = target ? projectById(store.state, target.projectId) : undefined
    const checkout = this.m.currentCheckout()
    this.ctx.explorer.setLocation(project?.name ?? '', branchName(checkout, this.m.isGit), this.m.isGit ? this.m.checkouts.length : 0, target ? `${project?.name ?? ''}\n${target.folder}` : '')
    this.ctx.explorer.setTreeTitle(target ? folderTail(target.folder) : '')
  }

  onDiskChange(key: string, paths: string[]): void {
    if (!this.m.visible || !this.m.target || normalizeFolder(this.m.target.folder) !== key) return
    window.clearTimeout(this.watchTimer)
    this.watchTimer = window.setTimeout(() => {
      void this.ctx.inspector.refreshTouches()
      this.ctx.tabs.checkOpenDocs(paths)
      const doc = this.m.active()
      if (doc && this.ctx.stage.previewing(doc) && diagramHasIncludes(doc.text())) this.ctx.preview.refreshDiagrams()
    }, WATCH_DEBOUNCE_MS)
  }

  async toggleChanges(): Promise<void> {
    await this.m.active()?.toggleChanges()
  }

  async showFileMode(): Promise<void> {
    const doc = this.m.active()
    if (doc?.changes) await doc.toggleChanges()
    doc?.editor?.focus()
  }

  setPreview(on: boolean): void {
    const doc = this.m.active()
    if (!doc) return
    if (on && doc.changes) void doc.toggleChanges()
    doc.setPreview(on)
    if (!on) doc.editor?.focus()
  }

  /** The doc the person is typing in: the one at the side when focus is in that group, otherwise the main one. */
  focusedDoc(): FileDoc | null {
    const side = this.m.set?.side
    if (side && this.ctx.group.el.contains(document.activeElement)) return this.m.set?.docs.get(side) ?? null
    return this.m.active()
  }

  async save(): Promise<void> {
    const doc = this.focusedDoc()
    if (!doc || !doc.dirty) return
    const outcome = await doc.save()
    if (outcome === 'saved') this.ctx.status.setFlash('Saved')
  }

  runCommand(command: FilesCommand): void {
    if (!this.m.visible) return
    if (command === 'copy-diagram' || command === 'save-diagram') void this.ctx.actions.exportDiagram(this.m.active()?.path, command === 'save-diagram')
    else if (command === 'toggle-inspector') this.ctx.inspector.toggleInspector()
    else if (command === 'toggle-explorer') this.ctx.inspector.toggleExplorer()
    else if (command === 'definition' || command === 'implementation' || command === 'references') void this.ctx.nav.go(command)
    else if (command === 'back') void this.ctx.nav.back()
    else if (command === 'forward') void this.ctx.nav.forward()
    else if (command === 'symbol') this.ctx.nav.openSymbolPicker()
    else if (command === 'line') this.ctx.nav.openLinePicker()
    else if (command === 'goto') this.ctx.nav.openGoto({})
    else if (command === 'goto-files') this.ctx.nav.openGoto({ query: '/' })
    else if (command === 'goto-symbols') this.ctx.nav.openGoto({ query: '#' })
    else if (command === 'ask') void this.ctx.tools.ask()
    else if (command === 'rename') {
      if (this.ctx.el.contains(document.activeElement)) void this.ctx.tools.rename()
    }
    else if (command === 'calls') this.ctx.tools.calls()
    else if (command === 'stale') void this.ctx.tools.stale()
    else if (command === 'follow') this.ctx.tools.toggleFollow()
    else if (command === 'next-problem' || command === 'previous-problem') this.stepProblem(command === 'next-problem' ? 1 : -1)
    else if (command === 'next-change' || command === 'previous-change') void this.ctx.review.stepChange(command === 'next-change' ? 1 : -1)
    else if (command === 'replace') this.ctx.explorer.setMode('search')
    else if (command === 'show-config') this.ctx.panel.show('config')
    else if (command === 'show-pr') this.ctx.panel.show('pr')
    else if (command === 'show-browser') this.ctx.panel.show('browser')
    else {
      if (!filesLayout().explorer.open) this.ctx.inspector.toggleExplorer()
      if (command === 'switch-branch') void this.ctx.menus.showBranchMenu(this.ctx.explorer.branchesAnchor())
      else this.ctx.menus.openLocationMenu(this.ctx.explorer.branchAnchor(), true)
    }
  }

  revealFolder(path: string): void {
    if (!filesLayout().explorer.open) this.ctx.inspector.toggleExplorer()
    this.ctx.explorer.setMode('files')
    this.ctx.explorer.tree.reveal(path)
    this.ctx.explorer.tree.focus()
  }

  stepProblem(direction: 1 | -1): void {
    const editor = this.m.active()?.editor
    if (editor && !editor.stepProblem(direction)) this.ctx.status.setFlash('This file has no problems marked.')
  }

  toolsHost(): ToolsHost {
    return {
      folder: () => this.m.target?.folder ?? null,
      prefix: () => this.m.set?.prefix ?? '',
      active: () => this.m.active(),
      say: (text) => this.ctx.status.setFlash(text),
      warn: (text) => toast(text),
      dirtyPaths: () => [...(this.m.set?.docs.values() ?? [])].filter((doc) => doc.dirty).map((doc) => doc.path),
      changedOnDisk: (paths) => {
        void this.ctx.tree.loadTree()
        this.ctx.tabs.checkOpenDocs(paths)
      },
      sessions: () => this.ctx.menus.liveSessions(),
      openAt: async (path, line) => void (await this.ctx.tabs.openFile(path, { pin: true, focus: true, line })),
      text: (path) => this.ctx.tabs.textOf(path),
      overlay: () => this.ctx.main,
      refreshAnnotations: () => this.ctx.review.syncAnnotations(),
      followTo: (path) => void this.ctx.review.followTo(path)
    }
  }

  onKey(event: KeyboardEvent): void {
    const target = event.target as HTMLElement
    const plain = !event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey
    if (target.closest('.nav-peek')) return
    if (event.key === 'Escape' && plain && this.ctx.nav.dismiss()) {
      event.preventDefault()
      event.stopPropagation()
      return
    }
    const typing = target.closest('input, textarea, select') !== null || (this.m.active()?.editor?.isTypingTarget(target) ?? false)
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 's') {
      event.preventDefault()
      event.stopPropagation()
      void this.save()
      return
    }
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key === '\\') {
      const doc = this.m.active()
      if (!doc) return
      event.preventDefault()
      event.stopPropagation()
      void this.ctx.tabs.openToSide(doc.path)
      return
    }
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'w') {
      const doc = this.m.active()
      if (!doc) return
      event.preventDefault()
      event.stopPropagation()
      void this.ctx.tabs.closeFile(doc.path)
      return
    }
    if (plain && this.ctx.explorer.currentMode() === 'review' && (event.key.toLowerCase() === 'n' || event.key.toLowerCase() === 'p') && !typing) {
      event.preventDefault()
      event.stopPropagation()
      void this.ctx.review.reviewStep(event.key.toLowerCase() === 'n' ? 1 : -1)
      return
    }
    if (plain && this.ctx.explorer.currentMode() === 'review' && event.key.toLowerCase() === 'v' && !typing) {
      event.preventDefault()
      event.stopPropagation()
      const path = this.m.set?.review.current ?? this.m.set?.active
      if (path) this.ctx.review.toggleViewed(path, !this.m.set?.review.viewed.has(path))
      this.ctx.explorer.review.focus()
      return
    }
  }

  /** Go to Everything's Ctrl+Enter and Shift+Enter: the place opens in the second group, which holds one file at a time. */
  private async openBeside(path: string, line: number, column: number): Promise<boolean> {
    await this.ctx.tabs.openToSide(path)
    const editor = this.m.set?.docs.get(path)?.editor
    if (!editor) return false
    editor.jumpTo(editor.posAt(line, column))
    return true
  }

  // Typing reports a change per keystroke; the view only redraws when something it shows differs.
  docChanged(doc: FileDoc): void {
    emitEditorChange()
    this.debug.docChanged(doc)
    const signature = `${doc.path}|${doc.status}|${doc.mtimeMs}|${doc.dirty}|${doc.readOnlyFile}|${doc.changes}|${doc.conflict}|${doc.gone}|${doc.noRepo}|${doc.deleted}|${doc.stat?.added}|${doc.stat?.removed}|${doc.newFile}|${doc.previewing}|${doc.sideBySide}`
    if (this.lastSignature.get(doc) === signature) return
    this.lastSignature.set(doc, signature)
    if (doc.path === this.m.set?.side) this.ctx.group.render(doc)
    if (doc !== this.m.active()) this.ctx.tabs.renderTabs()
    else this.renderAll()
  }

  cursorMoved(doc: FileDoc): void {
    if (doc !== this.m.active()) return
    this.ctx.nav.cursorMoved(doc)
    this.ctx.status.updateCursor()
    this.ctx.stage.renderSymbols()
  }

  renderAll(): void {
    emitEditorChange()
    this.ctx.tabs.renderTabs()
    this.ctx.stage.renderBar()
    this.ctx.stage.renderStage()
    this.ctx.status.renderStatus()
    this.ctx.inspector.renderTouches()
    this.ctx.inspector.renderOutline()
    this.ctx.review.renderReview()
    this.ctx.tabs.syncProblems()
  }

  applyEditorPrefs(prefs: EditorPrefs): void {
    for (const set of this.m.sets.values()) for (const doc of set.docs.values()) doc.setPrefs(prefs)
  }

  cancelActivation(): void {
    this.activationGate.cancel()
  }

  /** Files was shown while something blocked it from opening a checkout, so no checkout is open or watched yet. */
  needsActivation(): boolean {
    return !this.m.target || !this.watching
  }

  /** The touches changed under us (a session ended, a file was reverted): read them once more. */
  refreshTouchesSoon(): void {
    void this.ctx.inspector.refreshTouches()
  }

}

/** The session in front when Files opened, so every way into Files offers the way back, not only the ones that name it. */
function focusedReturn(state: AppState): FilesReturn | null {
  const view = derivePanes(state).find((candidate) => candidate.pane.id === (state.focusedId ?? state.panes[0]?.id))
  return view ? { paneId: view.pane.id, label: view.title } : null
}
