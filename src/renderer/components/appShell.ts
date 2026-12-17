import { ToolsView } from './toolsView'
import { ServicesView } from '../services/servicesView'
import { derivePanes } from '../derive'
import { h } from '../dom'
import type { AppState } from '../state'
import { store } from '../state'
import { saveSettings } from '../actions'
import { syncRecordingTitles } from '../replayActions'
import { clampSidebarWidth, DEFAULT_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH, MIN_SIDEBAR_WIDTH } from '../../shared/sidebarWidth'
import { AgentsViewComponent } from './agentsView'
import { BoardComponent } from './boardView'
import { FilesViewComponent } from './filesView'
import { GridComponent } from './grid'
import { ProjectsViewComponent } from './projectsView'
import { ReplayPickerComponent } from './replayPicker'
import { ReplayViewComponent } from './replayView'
import { LayoutsPopoverComponent } from './layoutsPopover'
import { OnboardingComponent } from './onboarding'
import { PaletteComponent } from './palette'
import { PeekOverlay } from './peekOverlay'
import { QuickPickComponent } from './quickpick'
import { ResumePickerComponent } from './resumePicker'
import { SettingsViewComponent } from './settingsView'
import { SkillsViewComponent } from './skillsView'
import { MissionsView } from './missionsView'
import { SidebarComponent } from './sidebar'
import { SidebarFrame } from './sidebarFrame'
import { panelDocked } from '../sessionsLayout'
import { ThemePickerComponent } from './themePicker'
import { UpdatePopoverComponent } from './updatePopover'
import { WhatsNewComponent } from './whatsNew'
import { TopBarComponent } from './topbar'
import { UsageViewComponent } from './usageView'
import { WorkViewComponent } from './workView'
import { InboxViewComponent } from './inboxView'
import { BriefViewComponent } from './briefView'
import { HomeViewComponent } from './homeView'
import { PrReviewViewComponent } from './prReviewView'
import { HttpViewComponent } from '../http/httpView'
import { isSidebarCollapsed } from './sidebar'
import { startTour } from './tour'
import { currentAccentChoice, currentTone, setAccentChoice, setTone } from '../themeManager'

export class AppShell {
  readonly el: HTMLElement
  private readonly topbar = new TopBarComponent()
  private readonly sidebar = new SidebarComponent()
  private readonly frame = new SidebarFrame()
  private framed = false
  private readonly sidebarResize = h('div', {
    class: 'sidebar-resize-handle',
    role: 'separator',
    'aria-label': 'Resize project panel',
    'aria-orientation': 'vertical',
    'aria-valuemin': MIN_SIDEBAR_WIDTH,
    'aria-valuemax': MAX_SIDEBAR_WIDTH,
    tabindex: '0'
  })
  private readonly grid = new GridComponent()
  private readonly board = new BoardComponent()
  private readonly projects = new ProjectsViewComponent()
  private readonly agents = new AgentsViewComponent()
  private readonly files = new FilesViewComponent()
  private readonly skills = new SkillsViewComponent()
  private readonly missions = new MissionsView()
  private readonly usage = new UsageViewComponent()
  private readonly work = new WorkViewComponent()
  private readonly inbox = new InboxViewComponent()
  private readonly brief = new BriefViewComponent()
  private readonly home = new HomeViewComponent()
  private readonly prReview = new PrReviewViewComponent()
  private readonly services = new ServicesView()
  private readonly tools = new ToolsView()
  private readonly http = new HttpViewComponent()
  private readonly settings = new SettingsViewComponent()
  private readonly replay = new ReplayViewComponent()
  private readonly replayPicker = new ReplayPickerComponent()
  private readonly quickPick = new QuickPickComponent(() => this.topbar.newSession)
  private readonly resumePicker = new ResumePickerComponent(() => this.topbar.newSession)
  private readonly onboarding = new OnboardingComponent()
  private readonly themePicker = new ThemePickerComponent(() => this.topbar.themeButton)
  private readonly updatePopover = new UpdatePopoverComponent(() => this.topbar.updatePill)
  private readonly whatsNew = new WhatsNewComponent()
  private readonly layoutsPopover = new LayoutsPopoverComponent(() => this.topbar.layoutsButton)
  private readonly palette = new PaletteComponent()
  private readonly peek = new PeekOverlay()
  private lastView: AppState['view'] = 'grid'
  private resizeStart: { pointerId: number; x: number; width: number } | null = null
  private resizeWidth = DEFAULT_SIDEBAR_WIDTH
  private autoTourTimer = 0
  private autoTourStarted = false

  constructor() {
    const main = h('div', { class: 'main' }, this.frame.bar, this.home.el, this.grid.el, this.board.el, this.projects.el, this.files.el, this.agents.el, this.missions.el, this.skills.el, this.usage.el, this.work.el, this.inbox.el, this.brief.el, this.prReview.el, this.http.el, this.tools.el, this.services.el, this.settings.el, this.replay.el)
    this.sidebarResize.addEventListener('pointerdown', this.onResizeStart)
    this.sidebarResize.addEventListener('pointermove', this.onResizeMove)
    this.sidebarResize.addEventListener('pointerup', this.onResizeEnd)
    this.sidebarResize.addEventListener('pointercancel', this.onResizeEnd)
    this.sidebarResize.addEventListener('keydown', this.onResizeKeyDown)
    this.el = h('div', { class: 'app' }, this.topbar.el, h('div', { class: 'body' }, this.sidebar.el, this.sidebarResize, main), this.peek.el)
  }

  /** The three style options are classes on the root, so a change shows at once and Classic carries no extra rules. */
  private applyAppearance(state: AppState): void {
    const { panes, frame, tone, accent } = state.settings.appearance
    this.el.classList.toggle('panes-quiet', panes === 'quiet')
    this.el.classList.toggle('tone-warm', tone === 'warm')
    if (tone !== currentTone()) setTone(tone, state.settings.theme)
    if (accent !== currentAccentChoice()) setAccentChoice(accent, state.settings.theme)
    const framed = frame === 'sidebar'
    this.el.classList.toggle('frame-sidebar', framed)
    if (framed !== this.framed) {
      this.framed = framed
      if (framed) this.frame.mount(this.topbar.frameParts)
      else {
        this.frame.unmount(this.topbar.frameParts)
        this.topbar.layOut()
      }
      this.sidebar.setFrame(framed ? this.frame : null)
    }
    this.topbar.el.hidden = framed
    if (framed) this.frame.updatePanel(state.view === 'grid' && state.settings.sessionsLayout === 'grid', panelDocked(state))
  }

  private setSidebarWidth(width: number): void {
    this.resizeWidth = clampSidebarWidth(width)
    // The untouched default is left to CSS, which narrows it on small windows so the panes keep their room.
    if (this.resizeWidth === DEFAULT_SIDEBAR_WIDTH) this.el.style.removeProperty('--sidebar-width')
    else this.el.style.setProperty('--sidebar-width', `${this.resizeWidth}px`)
    this.sidebarResize.setAttribute('aria-valuenow', String(this.resizeWidth))
  }

  private persistSidebarWidth(): void {
    const sidebarWidth = this.resizeWidth
    store.set((state) => ({ ...state, settings: { ...state.settings, sidebarWidth } }))
    void saveSettings({ sidebarWidth })
  }

  private readonly onResizeStart = (event: Event): void => {
    const pointer = event as PointerEvent
    if (pointer.button !== 0) return
    pointer.preventDefault()
    this.resizeStart = { pointerId: pointer.pointerId, x: pointer.clientX, width: this.sidebar.el.getBoundingClientRect().width }
    this.sidebarResize.setPointerCapture(pointer.pointerId)
    this.sidebarResize.classList.add('dragging')
  }

  private readonly onResizeMove = (event: Event): void => {
    const pointer = event as PointerEvent
    const start = this.resizeStart
    if (!start || start.pointerId !== pointer.pointerId) return
    this.setSidebarWidth(start.width + pointer.clientX - start.x)
  }

  private readonly onResizeEnd = (event: Event): void => {
    const pointer = event as PointerEvent
    if (!this.resizeStart || this.resizeStart.pointerId !== pointer.pointerId) return
    this.resizeStart = null
    this.sidebarResize.classList.remove('dragging')
    if (this.sidebarResize.hasPointerCapture(pointer.pointerId)) this.sidebarResize.releasePointerCapture(pointer.pointerId)
    this.persistSidebarWidth()
  }

  private readonly onResizeKeyDown = (event: Event): void => {
    const key = event as KeyboardEvent
    let width = this.resizeWidth
    if (key.key === 'ArrowLeft') width -= key.shiftKey ? 40 : 10
    else if (key.key === 'ArrowRight') width += key.shiftKey ? 40 : 10
    else if (key.key === 'Home') width = MIN_SIDEBAR_WIDTH
    else if (key.key === 'End') width = MAX_SIDEBAR_WIDTH
    else return
    key.preventDefault()
    key.stopPropagation()
    this.setSidebarWidth(width)
    this.persistSidebarWidth()
  }

  render(state: AppState): void {
    if (!state.settings.tourSeen && state.settings.onboardingDismissed && state.settings.projects.length > 0 && !state.onboardingOpen && !this.autoTourStarted) {
      this.autoTourStarted = true
      this.autoTourTimer = window.setTimeout(() => {
        if (store.state.settings.tourSeen || !store.state.settings.onboardingDismissed || store.state.settings.projects.length === 0 || document.querySelector('.tour-card')) return
        store.set((current) => ({ ...current, settings: { ...current.settings, tourSeen: true } }))
        void saveSettings({ tourSeen: true })
        startTour()
      }, 1200)
    }
    const views = derivePanes(state)
    syncRecordingTitles(views)
    this.applyAppearance(state)
    this.topbar.update(state, views)
    this.sidebar.update(state, views)
    this.setSidebarWidth(state.settings.sidebarWidth)
    // Files has its own project switcher, so the projects sidebar steps aside there (the saved collapsed setting is untouched).
    this.sidebar.el.hidden = state.view === 'files' && !this.framed
    this.sidebarResize.hidden = isSidebarCollapsed(state) || (state.view === 'files' && !this.framed)
    const boardShown = state.view === 'grid' && state.settings.sessionsLayout === 'board'
    this.grid.el.hidden = state.view !== 'grid' || boardShown
    this.projects.el.hidden = state.view !== 'projects'
    if (state.view === 'projects' && this.lastView !== 'projects') this.projects.show(state)
    else if (state.view === 'projects') this.projects.update(state)
    this.files.el.hidden = state.view !== 'files'
    this.files.update(state)
    this.agents.el.hidden = state.view !== 'agents'
    if (state.view === 'agents') this.agents.update(state)
    const missionsShown = state.view === 'missions'
    if (missionsShown && this.lastView !== 'missions') this.missions.show(true)
    else if (missionsShown) this.missions.refresh()
    else this.missions.show(false)
    this.skills.el.hidden = state.view !== 'skills'
    if (state.view === 'skills' && this.lastView !== 'skills') this.skills.show()
    this.usage.el.hidden = state.view !== 'usage'
    this.usage.update(state)
    this.work.el.hidden = state.view !== 'work'
    this.work.update(state)
    this.inbox.update(state)
    this.brief.update(state)
    this.home.update(state)
    this.prReview.update(state)
    this.http.update(state)
    this.tools.update(state)
    this.services.update(state)
    this.settings.el.hidden = state.view !== 'settings'
    if (state.view === 'settings' && this.lastView !== 'settings') this.settings.show()
    else if (state.view === 'settings') this.settings.update(state)
    this.replay.update(state)
    this.lastView = state.view
    this.board.update(state, boardShown)
    this.grid.update(state)
    this.quickPick.update(state, views)
    this.resumePicker.update(state)
    this.onboarding.update(state)
    this.themePicker.update(state)
    this.updatePopover.update(state)
    this.whatsNew.update(state)
    this.layoutsPopover.update(state)
    this.palette.update(state)
    this.replayPicker.update(state)
    this.peek.update(state)
  }
}
