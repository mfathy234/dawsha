import { openCustomizePip } from '../companionCustomize'
import { ACCESSORY_LABELS, PALETTE_LABELS, replayCompanionIntro, setCompanion } from './companion'
import {
  disableBridge,
  leaveSettings,
  enableBridge,
  openDataFolder,
  openOnboarding,
  openUpdateLink,
  openWhatsNew,
  resetHighlightRules,
  runUpdateAction,
  setAutoUpdateCheck,
  setFullAccess,
  setHighlights,
  setPaletteShortcut,
  setSessionInfo,
  saveSettings,
  setColorSessionsByTag,
  setDimOtherPanes,
  setLiveActivityMotion,
  setInventoryDensity,
  setFocusMovesSelected,
  setShowRecap,
  setRelayInMenu,
  setSleepHiddenTerminals,
  setShowTerminalImages,
  setFontLigatures,
  setReadingOnScroll,
  setLimitLineLength,
  setSidebarCollapsed,
  showSettingsSection,
  showView,
  toggleThemePicker
} from '../actions'
import { AGENTS, AGENT_NAMES, FULL_ACCESS_FLAGS } from '../../shared/agents'
import { setMiniWindow } from '../miniWindowSync'
import {
  HIGHLIGHT_COLORS,
  MAX_HIGHLIGHT_RULES,
  defaultHighlightRules,
  highlightBackground,
  highlightPreview,
  highlightTint,
  sameRules,
  validateRule,
  type HighlightColor,
  type HighlightRule,
  type HighlightTrigger,
  type HighlightSettings
} from '../../shared/highlights'
import { compareVersions } from '../../shared/version'
import { swatchGroup } from './swatchGroup'
import { selectMenu } from './selectMenu'
import { currentBundle } from '../themeManager'
import { entriesUpTo } from '../../shared/changelog'
import { DEFAULT_PALETTE_SHORTCUT } from '../../shared/settingsSchema'
import { isRemoteControlBuild } from '../../shared/remoteBuild'
import type { RemoteAccessState } from '../../shared/types'
import { formatShortcut, parseShortcut } from '../../shared/shortcuts'
import { updateStatusLine } from '../../shared/updates'
import { releaseTagUrl } from '../../shared/markdown'
import { h } from '../dom'
import { isOverlayOpen } from '../overlayOpen'
import { matchesQuery, sectionTitleMatches, sectionsMatching } from '../../shared/settingsSearch'
import { api } from '../api'
import { createRemoteAccessView } from './remoteAccessView'
import { CHANGELOG_ENTRIES } from '../changelog'
import { store, type AppState, type SettingsSection } from '../state'
import { entryBlock } from './whatsNew'
import { invalidateRecordingStats, recordingRows } from './recordingSettings'
import { exportSettingsFromUi, importSettingsFromUi } from '../settingsTransferActions'
import { pageHeader } from './pageHeader'
import './appearance.css'
import './settingsPolish.css'
import { McpServersPanel } from './mcpPanel'
import { AgentFeaturesPanel } from './agentFeaturesPanel'
import { AGENT_FEATURES_TEXT } from '../../shared/agentFeatures'
import { GRID_STYLE_LABELS, type GridStyle } from '../../shared/gridStyle'
import { setGridStyle } from '../sessionsLayout'
import { ACCENT_CHOICE_LABELS, DEFAULT_APPEARANCE, FRAME_STYLE_LABELS, OPENING_LAYOUT_LABELS, PANE_STYLE_LABELS, TONE_LABELS, isDesktopAppStyle, sameAppearance } from '../../shared/appearance'
import { backToClassic, setAppearance, setOpeningLayout, useDesktopAppStyle } from '../appearanceActions'
import { setDefaultView } from '../chat/chatActions'
import { ViewSwitch } from '../chat/viewSwitch'
import type { ChatAgent, SessionViews } from '../../shared/chatLog'
import { agentMark } from './agentMark'
import { savedPromptsRow } from './savedPromptsSettings'
import { presetsSettings } from './presetsSettings'
import { AccountsSettingsPanel } from './accountsSettings'
import { ConnectedAccountsPanel } from './connectedAccounts'
import { DesktopSettingsControls } from './desktopSettingsControls'
import { agentStatusSettings } from './agentStatusSettings'
import { themeSettings } from './themeSettings'
import { ShortcutSettings } from './shortcutSettings'
import { HttpSettingsPanel } from '../http/httpSettings'
import '../chat/chat.css'
import '../chat/chatChoice.css'

const SECTIONS: { id: SettingsSection; label: string; lede: string }[] = [
  { id: 'general', label: 'General', lede: 'Keyboard shortcut, sidebar, recordings and setup.' },
  { id: 'shortcuts', label: 'Keyboard shortcuts', lede: 'Choose a shortcut, then press a key combination. Esc cancels, Backspace removes it.' },
  { id: 'appearance', label: 'Appearance', lede: 'How Dawsha looks. Changes apply at once.' },
  { id: 'notifications', label: 'Notifications', lede: 'What Dawsha shows and tells you while sessions run.' },
  { id: 'agents', label: 'Agents', lede: 'How new sessions start for each agent.' },
  { id: 'agent-status', label: 'Agent status', lede: 'Recognise activity and approvals, protect sends and recover layouts.' },
  { id: 'http', label: 'HTTP', lede: 'Agent access, history and cookies for the HTTP workspace.' },
  { id: 'accounts', label: 'Accounts', lede: 'Claude logins Dawsha can switch between. Stored encrypted on this computer.' },
  { id: 'connected-accounts', label: 'Connected accounts', lede: 'Connect GitHub and Azure DevOps and choose which projects appear on the Board.' },
  { id: 'mcp', label: 'MCP', lede: 'The MCP servers each agent is set up with.' },
  { id: 'features', label: 'Claude Code features', lede: AGENT_FEATURES_TEXT.lede },
  { id: 'import', label: 'Import', lede: 'Bring settings from another Dawsha installation.' },
  ...(isRemoteControlBuild ? [{ id: 'remote' as const, label: 'Remote access', lede: 'Reach this Dawsha installation from your own devices.' }] : []),
  { id: 'updates', label: 'Updates', lede: 'Keep Dawsha current.' },
  { id: 'about', label: 'About', lede: 'Version, links and where your data lives.' }
]

const httpSettingsPanel = new HttpSettingsPanel()
const shortcutSettings = new ShortcutSettings()

const visibleSections = (_state: AppState): typeof SECTIONS => SECTIONS

const REPO_URL = 'https://github.com/mfathy234/dawsha'
const LINKS = [
  { id: 'settings-link-repo', label: 'GitHub repository', url: REPO_URL },
  { id: 'settings-link-releases', label: 'Releases', url: `${REPO_URL}/releases` },
  { id: 'settings-link-license', label: 'License (MIT)', url: `${REPO_URL}/blob/main/LICENSE` }
]

const CHAT_AGENTS: readonly ChatAgent[] = AGENTS

function row(title: string, control: HTMLElement | null, ...notes: (HTMLElement | null)[]): HTMLElement {
  return h(
    'div',
    { class: 'set-row' },
    h('div', { class: 'set-main' }, h('div', { class: 'set-name' }, title), ...notes),
    control ? h('div', { class: 'set-control' }, control) : null
  )
}

function checkbox(id: string, label: string, checked: boolean, disabled: boolean, onChange: (value: boolean) => void): HTMLElement {
  return h('button', {
    class: 'toggle', type: 'button', id, role: 'switch', 'aria-label': label,
    'aria-checked': String(checked), disabled,
    onClick: (event: Event) => {
      const button = event.currentTarget as HTMLButtonElement
      const next = button.getAttribute('aria-checked') !== 'true'
      button.setAttribute('aria-checked', String(next))
      onChange(next)
    }
  })
}

interface RuleDraft {
  pattern: string
  regex: boolean
  color: HighlightColor
  trigger: HighlightTrigger | null
}

const emptyDraft = (): RuleDraft => ({ pattern: '', regex: false, color: 'red', trigger: null })

const TRIGGER_CHOICES: ReadonlyArray<readonly [string, string]> = [['', 'Highlight only'], ['notify', 'Notify me'], ['needs', 'Mark as needs you']]
const TRIGGER_NOTES: Record<HighlightTrigger, string> = { notify: 'notifies', needs: 'marks needs you' }

const COLOR_LABELS: Record<HighlightColor, string> = { red: 'Red', amber: 'Amber', green: 'Green', blue: 'Blue', purple: 'Purple' }

export class SettingsViewComponent {
  readonly el = h('main', { class: 'settings-view', 'aria-label': 'Settings' })
  private readonly nav = h('div', { class: 'settings-nav', role: 'tablist', 'aria-orientation': 'vertical', 'aria-label': 'Settings sections' })
  private readonly search = h('input', { class: 'text-input settings-search', type: 'search', placeholder: 'Find in Settings', 'aria-label': 'Find in Settings', id: 'settings-search', onInput: () => this.onSearch() })
  private readonly panel = h('div', { class: 'settings-panel', role: 'tabpanel' })
  private readonly title = h('h2', { class: 'settings-section-title' })
  private readonly lede = h('p', { class: 'lede' })
  private signature = ''
  private changelogOpen = false
  private importPath = ''
  private readonly mcp = new McpServersPanel()
  private readonly features = new AgentFeaturesPanel()
  private readonly accountsPanel = new AccountsSettingsPanel()
  private readonly connectedAccounts = new ConnectedAccountsPanel()
  private readonly desktopControls = new DesktopSettingsControls(() => this.refresh())
  private navSection: string | null = null
  private shortcutDraft: string | null = null
  private shortcutError: string | null = null
  private addDraft: RuleDraft = emptyDraft()
  private addError: string | null = null
  private editIndex: number | null = null
  private editDraft: RuleDraft = emptyDraft()
  private editError: string | null = null
  private readonly highlightPreviewEl = h('div', { class: 'hl-preview', id: 'highlight-preview', role: 'group', 'aria-label': 'Preview of highlighted terminal lines' })
  private remoteAccess: RemoteAccessState | null = null
  private remoteError: string | null = null
  private remoteBusy = false
  private remoteChecking = false
  private remoteVerifiedAt = 0
  private remotePollTimer: ReturnType<typeof setTimeout> | null = null
  private pairingExpiryTimer: ReturnType<typeof setTimeout> | null = null
  private readonly remotePanel = createRemoteAccessView({
    state: () => this.remoteAccess,
    error: () => this.remoteError,
    busy: () => this.remoteBusy,
    checking: () => this.remoteChecking,
    run: (action) => this.runRemoteAction(action),
    refresh: () => this.refresh(),
    verify: () => void this.verifyRemote(true)
  })

  constructor() {
    if (isRemoteControlBuild) {
      void this.loadRemoteAccess().then(() => this.verifyRemote(true))
      window.addEventListener('focus', () => {
        if (this.el.getClientRects().length > 0) void this.verifyRemote()
      })
    }
    this.nav.addEventListener('keydown', (event) => this.onNavKey(event))
    this.search.addEventListener('keydown', (event) => this.onSearchKey(event))
    document.addEventListener('keydown', (event) => this.onEscape(event))
    this.panel.addEventListener('click', (event) => {
      const link = (event.target as HTMLElement).closest<HTMLAnchorElement>('a[data-link]')
      if (!link) return
      event.preventDefault()
      openUpdateLink(link.href)
    })
    this.el.append(
  pageHeader({ title: 'Settings', subtitle: 'Preferences for Dawsha.' }),
      h('div', { class: 'settings-body' }, h('aside', { class: 'settings-rail' }, h('button', { class: 'settings-back', type: 'button', id: 'settings-back', onClick: () => leaveSettings(true) }, h('span', { 'aria-hidden': 'true' }, '←'), 'Back to sessions'), this.search, this.nav), h('div', { class: 'settings-content' }, this.title, this.lede, this.panel))
    )
  }

  update(state: AppState, force = false): void {
    if (!force && this.editingField()) return
    const signature = JSON.stringify([
      state.settingsSection,
      state.settings.agentStatus,
      state.settings.desktop,
      state.settings.plantumlJarPath,
      this.desktopControls.revision,
      state.settings.paletteShortcut,
      state.settings.keybindings,
      state.settings.theme,
      state.settings.clipboardHistory,
      state.settings.appearance,
      state.settings.sessionsLayout,
      state.settings.sidebarCollapsed,
      state.settings.sessionViews,
      state.settings.savedPrompts,
      state.settings.fullAccess,
      state.settings.presets,
      state.settings.sessionInfo,
      { ...state.settings.companion, x: 0 },
      state.settings.warnUsageLimits,
      state.settings.accounts,
      state.settingsSection === 'connected-accounts' ? [state.settings.devops, state.settings.projects] : null,
      state.settings.catchUp,
      state.settings.watchPullRequests,
      state.settings.miniWindow.showOnMinimize,
      state.settings.autoUpdateCheck,
      state.settings.highlights,
      state.settings.recordings,
      state.settings.sleepHiddenTerminals,
      state.settings.shellDrawerHeight,
      state.settings.notifyLongCommands,
      state.settings.notifyTodoDone,
      state.settings.notifyTodoStuck,
      state.settings.showTerminalImages,
      state.settings.fontLigatures,
      state.settings.readingOnScroll,
      state.settings.limitLineLength,
      this.search.value,
      this.changelogOpen,
      this.remoteAccess,
      this.remoteError,
      this.remoteBusy,
      this.addError,
      this.editIndex,
      this.editError,
      state.bridge,
      state.update,
      state.info.version,
      state.info.userData,
      this.shortcutError,
      Math.floor(Date.now() / 60_000)
    ])
    if (signature === this.signature) return
    this.signature = signature
    this.render(state)
  }

  show(): void {
    invalidateRecordingStats()
    void this.desktopControls.reload()
    if (isRemoteControlBuild) void this.verifyRemote()
    this.refresh()
  }

  private refresh(): void {
    this.signature = ''
    this.update(store.state, true)
  }

  private editingField(): boolean {
    const active = document.activeElement
    if (!(active instanceof HTMLElement) || !this.el.contains(active)) return false
    return active.id === 'palette-shortcut' || active.hasAttribute('data-hl-field')
  }

  private render(state: AppState): void {
    const focusedId = (document.activeElement as HTMLElement | null)?.id
    const sections = visibleSections(state)
    const route = state.settingsSection === 'highlights' ? 'notifications' : state.settingsSection === 'changelog' ? 'about' : state.settingsSection
    const section = sections.find((s) => s.id === route) ?? sections[0]
    const query = this.search.value.trim()
    const filteredSections = sectionsMatching(sections, query)
    const navKey = `${section.id}|${sections.length}|${query}`
    if (this.navSection !== navKey) {
      this.navSection = navKey
      this.nav.replaceChildren(...(filteredSections.length
        ? filteredSections.map((s) => this.tab(s, s.id === section.id))
        : [h('p', { class: 'settings-no-match', role: 'status' }, 'No matching settings sections')]))
    }
    this.title.replaceChildren(section.label)
    if (section.id === 'remote') {
      this.title.append(h('span', { id: 'remote-settings-beta', class: 'beta-badge' }, 'Beta'))
    }
    this.lede.textContent = section.lede
    this.panel.setAttribute('aria-labelledby', `settings-tab-${section.id}`)
    this.panel.replaceChildren(...this.body(section.id, state))
    this.applyQuery(section, query)
    if (focusedId && this.el.contains(document.activeElement) === false) document.getElementById(focusedId)?.focus()
  }

  private onSearch(): void {
    const query = this.search.value.trim()
    const matches = sectionsMatching(visibleSections(store.state), query)
    const current = store.state.settingsSection === 'highlights' ? 'notifications' : store.state.settingsSection === 'changelog' ? 'about' : store.state.settingsSection
    if (query !== '' && matches.length > 0 && !matches.some((item) => item.id === current)) showSettingsSection(matches[0].id)
    this.refresh()
  }

  private onSearchKey(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    if (this.search.value !== '') {
      this.search.value = ''
      this.onSearch()
    } else this.search.blur()
  }

  private readonly onEscape = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape' || event.defaultPrevented || store.state.view !== 'settings' || isOverlayOpen()) return
    const active = document.activeElement
    if (active instanceof HTMLElement && (active.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(active.tagName))) return
    event.preventDefault()
    if (this.search.value !== '') {
      this.search.value = ''
      this.onSearch()
      return
    }
    leaveSettings()
  }

  /** While searching, only the blocks of the open section that match are kept, and they are marked. */
  private applyQuery(section: (typeof SECTIONS)[number], query: string): void {
    if (query === '' || section.id === 'mcp' || section.id === 'features' || section.id === 'accounts' || section.id === 'connected-accounts') return
    const everything = sectionTitleMatches(section, query)
    for (const block of Array.from(this.panel.children) as HTMLElement[]) {
      const hit = matchesQuery(query, block.textContent ?? '')
      block.hidden = !everything && !hit
      block.classList.toggle('set-match', !everything && hit)
    }
  }

  private tab(section: (typeof SECTIONS)[number], selected: boolean): HTMLElement {
    return h(
      'button',
      {
        class: `settings-tab${selected ? ' selected' : ''}`,
        type: 'button',
        role: 'tab',
        id: `settings-tab-${section.id}`,
        'aria-selected': String(selected),
        tabindex: selected ? 0 : -1,
        onClick: () => showSettingsSection(section.id)
      },
      section.label
    )
  }

  private onNavKey(event: KeyboardEvent): void {
    const sections = visibleSections(store.state)
    const index = sections.findIndex((s) => s.id === store.state.settingsSection)
    const step = event.key === 'ArrowDown' || event.key === 'ArrowRight' ? 1 : event.key === 'ArrowUp' || event.key === 'ArrowLeft' ? -1 : 0
    const target = event.key === 'Home' ? 0 : event.key === 'End' ? sections.length - 1 : (index + step + sections.length) % sections.length
    if (step === 0 && event.key !== 'Home' && event.key !== 'End') return
    event.preventDefault()
    showSettingsSection(sections[target].id)
    requestAnimationFrame(() => document.getElementById(`settings-tab-${sections[target].id}`)?.focus())
  }

  private body(section: SettingsSection, state: AppState): HTMLElement[] {
    switch (section) {
      case 'general':
        return this.general(state)
      case 'agent-status':
        return agentStatusSettings(state.settings)
      case 'http':
        return httpSettingsPanel.rows()
      case 'shortcuts':
        return shortcutSettings.rows(state)
      case 'appearance':
        return [
          this.desktopStyleCard(state),
          ...themeSettings(state),
          ...this.appearanceRows(state),
          row('Theme', h('button', { class: 'btn', type: 'button', id: 'settings-theme-picker', onClick: () => toggleThemePicker() }, 'Choose theme')),
          row('Sessions grid', this.gridStyles(state.settings.gridStyle)),
          row('Large session', checkbox('focus-moves-selected', 'Move the session I pick to the large spot', state.settings.focusMovesSelected, false, setFocusMovesSelected), h('p', { class: 'hint' }, state.settings.focusMovesSelected ? 'On: the session you select becomes the large one.' : 'Off: the large session stays put. Selecting a side session just focuses it there. Applies to Calm focus.'))
        ]
      case 'import':
        return [h('div', { class: 'settings-import' },
          h('p', { class: 'hint' }, 'Choose a settings file to preview its projects and preferences before importing.'),
          h('div', { class: 'set-inline' },
            h('input', { class: 'text-input settings-import-path', id: 'settings-import-path', type: 'text', readonly: true, value: this.importPath, placeholder: 'No file selected', 'aria-label': 'Settings file' }),
            h('button', { class: 'btn', type: 'button', id: 'import-settings', onClick: () => void importSettingsFromUi((path) => { this.importPath = path; this.refresh() }) }, 'Browse'),
            h('button', { class: 'btn', type: 'button', id: 'export-settings', onClick: () => void exportSettingsFromUi() }, 'Export settings')
          ))]
      case 'notifications':
        return [...this.notifications(state), ...this.highlights(state)]
      case 'agents':
        return this.agents(state)
      case 'accounts':
        this.accountsPanel.activate(state.settings.accounts)
        return [this.accountsPanel.el]
      case 'connected-accounts':
        this.connectedAccounts.activate(state.settings.devops)
        return [this.connectedAccounts.el]
      case 'mcp':
        this.mcp.activate()
        return [this.mcp.el]
      case 'features':
        this.features.activate()
        return [this.features.el]
      case 'updates':
        return this.updates(state)
      case 'highlights':
        return this.highlights(state)
      case 'remote':
        return this.remoteAccessBody()
      case 'changelog':
        return [...this.about(state), ...this.changelog(state)]
      default:
        return [...this.about(state), ...this.changelog(state)]
    }
  }

  private sessionViewRows(views: SessionViews): HTMLElement {
    return h(
      'div',
      { class: 'set-views' },
      ...CHAT_AGENTS.map((agent) => {
        const switcher = new ViewSwitch(`Open ${AGENT_NAMES[agent]} sessions as`)
        switcher.el.id = `default-view-${agent}`
        switcher.update(views[agent], (view) => setDefaultView(agent, view))
        return h('div', { class: 'set-view' }, h('span', { class: 'set-view-name' }, agentMark(agent), AGENT_NAMES[agent]), switcher.el)
      })
    )
  }

  private desktopStyleCard(state: AppState): HTMLElement {
    const on = isDesktopAppStyle(state.settings.appearance)
    return h('div', { class: 'set-style-card', id: 'settings-desktop-style' },
      h('div', { class: 'set-main' },
        h('div', { class: 'set-name' }, 'Desktop app style'),
        h('p', { class: 'hint' }, 'Turns on Quiet panes, Sidebar frame and Warm tone in one step.')
      ),
      h('div', { class: 'set-style-actions' },
        on ? h('span', { class: 'set-style-state', id: 'appearance-desktop-on', role: 'status' }, 'On') : h('button', { class: 'btn primary', type: 'button', id: 'appearance-use-desktop', onClick: () => useDesktopAppStyle() }, 'Use it'),
        h('button', { class: 'btn', type: 'button', id: 'appearance-back-classic', disabled: sameAppearance(state.settings.appearance, { ...DEFAULT_APPEARANCE, accent: state.settings.appearance.accent }), onClick: () => backToClassic() }, 'Back to Classic')
      )
    )
  }

  private appearanceRows(state: AppState): HTMLElement[] {
    const { appearance, sessionsLayout } = state.settings
    return [
      row('Panes', this.choice('appearance-panes', 'Panes', PANE_STYLE_LABELS, appearance.panes, (panes) => setAppearance({ panes })), h('p', { class: 'hint' }, 'Quiet: rounded panes, a calmer header, and one line that sums up the last reply with Review, Commit and Undo.')),
      row('Frame', this.choice('appearance-frame', 'Frame', FRAME_STYLE_LABELS, appearance.frame, (frame) => setAppearance({ frame })), h('p', { class: 'hint' }, 'Sidebar: New session, Search and the Sessions, Missions, Files, Work and Skills tabs move into the sidebar, and the top bar goes away.')),
      row('Tone', this.choice('appearance-tone', 'Tone', TONE_LABELS, appearance.tone, (tone) => setAppearance({ tone })), h('p', { class: 'hint' }, "Warm: neutral greys instead of blue greys. Your theme's accent stays.")),
      row('Accent', this.choice('appearance-accent', 'Accent', ACCENT_CHOICE_LABELS, appearance.accent, (accent) => setAppearance({ accent })), h('p', { class: 'hint' }, "Emerald keeps your theme's colour. Ember paints orange over any theme, in light and dark.")),
      row('Layout when Dawsha opens', this.choice('appearance-layout', 'Layout when Dawsha opens', OPENING_LAYOUT_LABELS, sessionsLayout, setOpeningLayout), h('p', { class: 'hint' }, 'You can switch at any time from the View menu.')),
      ...this.companionRows(state)
    ]
  }

  private companionRows(state: AppState): HTMLElement[] {
    const pet = state.settings.companion
    const off = !pet.enabled
    return [
      row('Companion', checkbox('companion-toggle', 'Show the Dawsha puppy', pet.enabled, false, (enabled) => setCompanion({ enabled })),
        h('p', { class: 'hint' }, 'Pip, a puppy that sits in the window. Its eyes follow your cursor, it types while sessions work, barks when one needs you (click it to go there), cheers when one finishes and sleeps when nothing runs. Drag it anywhere, right-click it for options.')),
      row('Introduction', h('button', { class: 'btn', type: 'button', id: 'companion-replay-intro', onClick: () => replayCompanionIntro() }, 'Replay introduction'), h('p', { class: 'hint' }, 'Pip says hello again and shows what it does. It plays once, the first time it appears.')),
      ...(off ? [] : [
        row('Colour', this.choice('companion-palette', 'Companion colour', PALETTE_LABELS, pet.palette, (palette) => setCompanion({ palette }))),
        row('Wearing', this.choice('companion-accessory', 'Companion accessory', ACCESSORY_LABELS, pet.accessory, (accessory) => setCompanion({ accessory }))),
        row('Size', this.choice('companion-size', 'Companion size', { small: 'Small', medium: 'Medium', large: 'Large' } as const, pet.size, (size) => setCompanion({ size }))),
        row('Reactions', checkbox('companion-reacts', 'React to sessions', pet.reacts, false, (reacts) => setCompanion({ reacts })), h('p', { class: 'hint' }, 'Off: it just sits there.')),
        row('Customize', h('button', { class: 'btn', type: 'button', id: 'companion-customize-open', onClick: () => { void openCustomizePip() } }, 'Customize Pip…'), h('p', { class: 'hint' }, 'Coat, accessory, behaviour and quiet hours in one place. Click Pip for its menu.')),
        row('Coat', checkbox('companion-match-accent', 'Match the accent colour (mint for Emerald, peach for Ember)', pet.matchAccent, false, (matchAccent) => setCompanion({ matchAccent }))),
        row('Walks to what needs you', checkbox('companion-walks', 'Walk to the pane that needs an answer and offer Allow or Open', pet.walks, !pet.reacts, (walks) => setCompanion({ walks }))),
        row('Away recap', checkbox('companion-recap', 'Tell me what happened when I was away for 10 minutes or more', pet.recap, false, (recap) => setCompanion({ recap }))),
        row('Celebrations', checkbox('companion-celebrates', 'Cheer for merged PRs, finished missions and relay handovers', pet.celebrates, false, (celebrates) => setCompanion({ celebrates }))),
        row('Nudges', checkbox('companion-nudges', 'Suggest switching a relay to another agent near a usage limit', pet.nudges, !pet.reacts, (nudges) => setCompanion({ nudges }))),
        row('Quiet hours', checkbox('companion-quiet', 'Nap and stay silent from ' + pet.quietFrom + ' to ' + pet.quietTo + '; only a session that needs you wakes Pip', pet.quietHours, false, (quietHours) => setCompanion({ quietHours })), h('p', { class: 'hint' }, 'Change the times in Customize Pip.')),
        row('Companion sound', checkbox('companion-sound', 'Play a short sound when a session needs you or finishes', pet.sound, !pet.reacts, (sound) => setCompanion({ sound })))
      ])
    ]
  }

  private choice<T extends string>(id: string, label: string, labels: Readonly<Record<T, string>>, selected: T, pick: (value: T) => void): HTMLElement {
    return h('div', { class: 'segmented', id, role: 'group', 'aria-label': label },
      ...(Object.keys(labels) as T[]).map((value) => h('button', { class: 'tab', type: 'button', 'data-value': value, 'aria-pressed': String(value === selected), onClick: () => pick(value) }, labels[value]))
    )
  }

  private gridStyles(selected: GridStyle): HTMLElement {
    return h('div', { class: 'segmented settings-grid-style', role: 'group', 'aria-label': 'Sessions grid style' },
      ...(['focus', 'tiles'] as const).map((style) => h('button', {
        class: 'tab', type: 'button', 'aria-pressed': String(style === selected),
        onClick: () => setGridStyle(style)
      }, GRID_STYLE_LABELS[style]))
    )
  }

  private async loadRemoteAccess(): Promise<void> {
    const remote = api.remoteAccess
    if (!remote) return
    try {
      this.remoteAccess = await remote.getState()
      this.remoteError = null
    } catch (error) {
      this.remoteError = (error as Error).message || 'Remote Access status could not be loaded.'
      if (this.remoteAccess?.pairing && this.remoteAccess.pairing.expiresAt <= Date.now()) {
        this.remoteAccess = { ...this.remoteAccess, pairing: null }
      }
    }
    this.refresh()
  }

  // Ask main to check the tunnel end to end before the link or QR is shown, so a stale address is never presented as working.
  private async verifyRemote(force = false): Promise<void> {
    const remote = api.remoteAccess
    if (!remote || this.remoteChecking || this.remoteAccess?.status !== 'available') return
    if (!force && Date.now() - this.remoteVerifiedAt < 60_000) return
    this.remoteChecking = true
    this.refresh()
    try { this.remoteAccess = await remote.verify() } catch (error) {
      this.remoteError = (error as Error).message || 'Remote Access could not be checked.'
    } finally {
      this.remoteChecking = false
      this.remoteVerifiedAt = Date.now()
      this.refresh()
    }
  }

  private async runRemoteAction(action: () => Promise<RemoteAccessState>): Promise<void> {
    this.remoteBusy = true
    this.remoteError = null
    this.refresh()
    try { this.remoteAccess = await action() } catch (error) {
      this.remoteError = (error as Error).message || 'Remote Access could not be changed.'
    } finally {
      this.remoteBusy = false
      this.refresh()
    }
  }

  private remoteAccessBody(): HTMLElement[] {
    const state = this.remoteAccess
    if (!api.remoteAccess) return []
    if (this.pairingExpiryTimer) clearTimeout(this.pairingExpiryTimer)
    this.pairingExpiryTimer = state?.enabled && state.pairing && state.pairing.expiresAt > Date.now()
      ? setTimeout(() => {
          this.pairingExpiryTimer = null
          void this.loadRemoteAccess()
        }, Math.max(0, state.pairing.expiresAt - Date.now()) + 50)
      : null
    if (this.remotePollTimer) clearTimeout(this.remotePollTimer)
    const pollMs = state?.status === 'connecting' || state?.status === 'reconnecting' ? 2000 : state?.status === 'dropped' ? 5000 : state?.status === 'available' ? 15_000 : 0
    this.remotePollTimer = pollMs ? setTimeout(() => { this.remotePollTimer = null; void this.loadRemoteAccess() }, pollMs) : null
    return this.remotePanel.build()
  }

  // Local diagram tools. Kept separate from Appearance and portable preferences.
  private diagramSettings(state: AppState): HTMLElement {
    const path = h('input', {
      class: 'text-input', type: 'text', id: 'plantuml-jar-path',
      value: state.settings.plantumlJarPath, placeholder: 'Use the Dawsha download',
      'aria-label': 'PlantUML jar path', dir: 'auto'
    })
    const save = (): void => {
      const plantumlJarPath = path.value.trim()
      if (plantumlJarPath === store.state.settings.plantumlJarPath) return
      store.set((current) => ({ ...current, settings: { ...current.settings, plantumlJarPath } }))
      void saveSettings({ plantumlJarPath })
    }
    path.addEventListener('change', save)
    path.addEventListener('keydown', (event) => { if (event.key === 'Enter') { save(); path.blur() } })
    return row('PlantUML', path, h('p', { class: 'hint' }, 'Optional path to an existing PlantUML jar on this computer. Leave blank for the one-time MIT download in Files. Java is required.'))
  }

  private general(state: AppState): HTMLElement[] {
    const draft = this.shortcutDraft ?? formatShortcut(parseShortcut(state.settings.paletteShortcut) ?? parseShortcut(DEFAULT_PALETTE_SHORTCUT)!)
    const input = h('input', {
      class: `text-input mono${this.shortcutError ? ' invalid' : ''}`,
      type: 'text',
      id: 'palette-shortcut',
      value: draft,
      'aria-label': 'Command palette shortcut',
      'aria-invalid': String(this.shortcutError !== null),
      'aria-describedby': 'palette-shortcut-error',
      spellcheck: 'false'
    })
    input.addEventListener('input', () => {
      this.shortcutDraft = input.value
      if (this.shortcutError) {
        this.shortcutError = null
        input.classList.remove('invalid')
        document.getElementById('palette-shortcut-error')?.remove()
      }
    })
    input.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') {
        event.preventDefault()
        this.commitShortcut(input.value)
      }
    })
    input.addEventListener('blur', () => {
      if (this.shortcutDraft !== null) this.commitShortcut(input.value)
    })
    const reset = h(
      'button',
      {
        class: 'btn ghost small',
        type: 'button',
        id: 'palette-shortcut-reset',
        disabled: state.settings.paletteShortcut === DEFAULT_PALETTE_SHORTCUT && this.shortcutDraft === null,
        onMouseDown: (event: Event) => event.preventDefault(),
        onClick: () => this.resetShortcut()
      },
      'Reset'
    )
    return [
      ...this.desktopControls.rows(state.settings, row, checkbox),
      this.diagramSettings(state),
      row(
        'Command palette shortcut',
        h('div', { class: 'set-inline' }, input, reset),
        h('p', { class: 'hint' }, navigator.platform.toLowerCase().includes('mac')
          ? 'Command or Option plus a key. Command+Shift+P always works too.'
          : `Ctrl or Alt plus a key, such as ${DEFAULT_PALETTE_SHORTCUT} or Alt+Space. Ctrl+Shift+P always works too.`),
        this.shortcutError ? h('p', { class: 'field-error', id: 'palette-shortcut-error', role: 'alert' }, this.shortcutError) : null
      ),
      row('Sessions', checkbox('dim-other-panes', "Dim sessions you're not working in", state.settings.dimOtherPanes, false, setDimOtherPanes), h('p', { class: 'hint' }, 'Keep the focused session clear while the others stay visible.')),
      row('Dev ports', checkbox('show-all-ports', 'Show system and background ports', state.settings.showAllPorts, false, (on: boolean) => {
        store.set(s => ({ ...s, settings: { ...s.settings, showAllPorts: on } }))
        void saveSettings({ showAllPorts: on })
      }), h('p', { class: 'hint' }, 'Dev ports hides well-known ports below 1024, Windows and macOS services, Dawsha\'s own listeners and servers that only listen on a network address. Turn this on to list them all.')),
      row('Live activity', checkbox('live-activity-motion', 'Animate what the agent touches in In this chat', state.settings.liveActivityMotion, false, setLiveActivityMotion), h('p', { class: 'hint' }, 'New files, connectors and skills slide in, rows the agent reads or edits again glow, and counts tick up. Off keeps the tab still; reduced motion in Windows also turns it off.')),
      row('In this chat density', checkbox('inventory-compact', 'Compact rows in In this chat', state.settings.sidePanel.inventoryDensity === 'compact', false, (on: boolean) => setInventoryDensity(on ? 'compact' : 'comfortable')), h('p', { class: 'hint' }, 'Shorter rows fit more on small windows. The card menu switches it too.')),
      row('Open sessions as', null, this.sessionViewRows(state.settings.sessionViews), h('p', { class: 'hint' }, 'Shells always open as terminals. New session can override it, and each session remembers its own choice.')),
      row('Relay chat', checkbox('relay-in-menu', 'Show Relay chat in the New session menu', state.settings.relayInMenu, false, setRelayInMenu), h('p', { class: 'hint' }, 'One chat that several agents take turns in. Ctrl+Shift+M and the command palette still start one when this is off.')),
      savedPromptsRow(state.settings.savedPrompts),
      row('Tag colours', checkbox('color-sessions-by-tag', 'Colour sessions by their tag (bug, feature, ...)', state.settings.colorSessionsByTag, false, setColorSessionsByTag), h('p', { class: 'hint' }, 'Use a tag colour on each session pane.')),
      row('Clipboard history', checkbox('clipboard-history', 'Keep text I copy in Dawsha', state.settings.clipboardHistory, false, (on: boolean) => {
        store.set(s => ({ ...s, settings: { ...s.settings, clipboardHistory: on } }))
        void saveSettings({ clipboardHistory: on })
      }), h('p', { class: 'hint' }, 'The Clipboard button in the top bar lists it. Anything that looks like a token, key or password is never kept. The history is encrypted on this computer and holds up to 100 clips.')),
      row('Recap', checkbox('show-recap', 'Show a one-line recap in each session', state.settings.showRecap, false, setShowRecap), h('p', { class: 'hint' }, 'Keep the latest session summary below its title.')),
      row('Terminal rendering', checkbox('sleep-hidden-terminals', 'Sleep hidden terminals', state.settings.sleepHiddenTerminals, false, setSleepHiddenTerminals), h('p', { class: 'hint' }, 'Release WebGL rendering after a hidden terminal has been out of view for one minute.')),
      row('Show images in the terminal', checkbox('show-terminal-images', 'Show images in the terminal', state.settings.showTerminalImages, false, setShowTerminalImages), h('p', { class: 'hint' }, 'Display inline images; keep up to 32 MB per terminal.')),
      row('Line length', checkbox('limit-line-length', 'Limit line length in full screen', state.settings.limitLineLength, false, setLimitLineLength), h('p', { class: 'hint' }, 'Keep the terminal to 120 columns so long lines stay easy to read.')),
      row('Reading view', checkbox('reading-on-scroll', 'Open it when I scroll far back', state.settings.readingOnScroll, false, setReadingOnScroll), h('p', { class: 'hint' }, 'It folds long output into one row per command. Ctrl+Alt+Shift+R opens it from the keyboard; Ctrl+Alt+R opens the session summary.')),
      row('Font ligatures', checkbox('font-ligatures', 'Font ligatures', state.settings.fontLigatures, false, setFontLigatures), h('p', { class: 'hint' }, 'Join programming symbols in fonts that support ligatures.')),
      row('Shell drawer height', h('input', { class: 'text-input shell-drawer-setting', type: 'number', min: '120', max: '600', value: String(state.settings.shellDrawerHeight), 'aria-label': 'Shell drawer height', onChange: (event: Event) => {
        const height = Math.round(Math.min(600, Math.max(120, Number((event.target as HTMLInputElement).value) || 240)))
        store.set(s => ({ ...s, settings: { ...s.settings, shellDrawerHeight: height } }))
        void saveSettings({ shellDrawerHeight: height })
      } }), h('p', { class: 'hint' }, 'Height in pixels. Ctrl+` opens the shell; drag its top edge to resize it.')),
      row('Sidebar', checkbox('sidebar-collapsed', 'Start with the sidebar collapsed', state.settings.sidebarCollapsed, false, setSidebarCollapsed), h('p', { class: 'hint' }, 'Open the project tree when the app starts.')),
      row(
        'Getting started',
        h('button', { class: 'btn ghost small', type: 'button', id: 'getting-started', onClick: () => openOnboarding() }, 'Getting started…'),
        h('p', { class: 'hint' }, 'Reopen the setup guide for projects, agents and session info.')
      ),
      h('h3', { class: 'set-subhead', id: 'recordings-heading' }, 'Recordings'),
      ...recordingRows(state, () => this.refresh()),
    ]
  }

  private commitShortcut(text: string): void {
    const binding = parseShortcut(text)
    if (!binding) {
      this.shortcutDraft = text
      this.shortcutError = text.trim() === '' ? 'Enter a shortcut.' : `"${text.trim()}" is not a valid shortcut. Use Ctrl or Alt plus a letter, digit, F1–F12 or a named key.`
      this.refresh()
      return
    }
    this.shortcutDraft = null
    this.shortcutError = null
    setPaletteShortcut(formatShortcut(binding))
    this.refresh()
  }

  private resetShortcut(): void {
    this.shortcutDraft = null
    this.shortcutError = null
    setPaletteShortcut(DEFAULT_PALETTE_SHORTCUT)
    this.refresh()
  }

  private notifications(state: AppState): HTMLElement[] {
    const { bridge, settings } = state
    const info = settings.sessionInfo
    const toggleBridge = (on: boolean): void => {
      void (on ? enableBridge() : disableBridge()).finally(() => this.refresh())
    }
    return [
      row(
        'Session info',
        checkbox('bridge-toggle', 'Show live session info', bridge.installed, bridge.busy, toggleBridge),
        h('p', { class: 'hint' }, 'Adds a status line to ~/.claude/settings.json after you confirm. Turning it off restores the old one.'),
        bridge.error ? h('p', { class: 'note error set-note', id: 'bridge-error', role: 'alert' }, bridge.error) : null,
        bridge.note ? h('p', { class: 'note set-note', id: 'bridge-note' }, bridge.note) : null
      ),
      // Mini window preferences share the existing notification controls.
      row('Mini window', checkbox('mini-minimize-toggle', 'Show the Mini window when Dawsha is minimized', settings.miniWindow.showOnMinimize, false, value => setMiniWindow({ showOnMinimize: value })), h('p', { class: 'hint' }, 'A small window that follows your sessions while Dawsha is minimized.')),
      row('Notifications', checkbox('notify-toggle', 'Notify when a session is done or needs you', info.notifications, false, (value) => setSessionInfo({ notifications: value })), h('p', { class: 'hint' }, 'Tell me when a session is done or needs me.')),
      row('Long shell commands', checkbox('notify-long-commands', 'Notify when a long shell command finishes', settings.notifyLongCommands, !info.notifications, value => {
        store.set(s => ({ ...s, settings: { ...s.settings, notifyLongCommands: value } }))
        void saveSettings({ notifyLongCommands: value })
      }), h('p', { class: 'hint' }, 'After 30 seconds, notify if the shell is hidden or Dawsha is unfocused.')),
      row('To-do list done', checkbox('notify-todo-done', 'When a to-do list is done', settings.notifyTodoDone, !info.notifications, value => {
        store.set(s => ({ ...s, settings: { ...s.settings, notifyTodoDone: value } }))
        void saveSettings({ notifyTodoDone: value })
      }), h('p', { class: 'hint' }, 'Notify when every step of a to-do list is done, unless you are looking at that session.')),
      row('To-do step stuck', checkbox('notify-todo-stuck', 'When a to-do step looks stuck', settings.notifyTodoStuck, !info.notifications, value => {
        store.set(s => ({ ...s, settings: { ...s.settings, notifyTodoStuck: value } }))
        void saveSettings({ notifyTodoStuck: value })
      }), h('p', { class: 'hint' }, 'Notify once when a working session has had one step in progress for 10 minutes with no activity in its log.')),
      row('Warn me before a usage limit', checkbox('usage-warning-toggle', 'Warn me before a usage limit', settings.warnUsageLimits, false, value => {
        store.set(s => ({ ...s, settings: { ...s.settings, warnUsageLimits: value } }))
        void saveSettings({ warnUsageLimits: value })
      }), h('p', { class: 'hint' }, 'Warn at 80% and 95% of Claude and Codex 5-hour and weekly limits, on the desktop or in the app when notifications are off.')),
      row('Catch-up', checkbox('catch-up-toggle', 'Show a catch-up when I come back', settings.catchUp, false, value => {
        store.set(s => ({ ...s, settings: { ...s.settings, catchUp: value } }))
        void saveSettings({ catchUp: value })
      }), h('p', { class: 'hint' }, 'After 20 minutes away, list what needs you, what finished and what failed.')),
      row('Watch pull requests', checkbox('watch-prs-toggle', 'Watch pull requests', settings.watchPullRequests, false, value => {
        store.set(s => ({ ...s, settings: { ...s.settings, watchPullRequests: value } }))
        void saveSettings({ watchPullRequests: value })
      }), h('p', { class: 'hint' }, 'Check GitHub for the pull request of each session and show its status. Off means no gh calls, no status chip and no pull request notifications.')),
      row('Sound', checkbox('sound-toggle', 'Play a sound with notifications', info.sound, !info.notifications, (value) => setSessionInfo({ sound: value })), h('p', { class: 'hint' }, 'Play a sound with each notification.'))
    ]
  }

  private agents(state: AppState): HTMLElement[] {
    const rows = AGENTS.map((agent) =>
      row(
        AGENT_NAMES[agent],
        checkbox(`settings-full-access-${agent}`, 'Start with full access', state.settings.fullAccess[agent], false, (value) => setFullAccess(agent, value)),
        h('p', { class: 'hint' }, `Runs without approval prompts (${FULL_ACCESS_FLAGS[agent]}). Applies to new sessions.`)
      )
    )
    const manage = row(
      'Installs',
      h('button', { class: 'btn ghost small', type: 'button', id: 'settings-manage-agents', onClick: () => showView('agents') }, 'Manage installs in Agent tools'),
      h('p', { class: 'hint' }, 'Install or update the command-line agents.')
    )
    return [...rows, manage, ...presetsSettings(state)]
  }

  private updates(state: AppState): HTMLElement[] {
    const { update, settings, info } = state
    const busy = update.status === 'checking' || update.status === 'downloading' || update.mode === 'dev'
    const controls: HTMLElement[] = []
    if (update.status === 'available') {
      controls.push(update.mode === 'portable'
        ? h('button', { class: 'btn primary small', type: 'button', id: 'settings-update-download', onClick: () => openUpdateLink(releaseTagUrl(update.version ?? '')) }, 'Download')
        : h('button', { class: 'btn primary small', type: 'button', id: 'settings-update-download', onClick: () => void runUpdateAction('download') }, 'Download and install'))
    } else if (update.status === 'ready') {
      controls.push(h('button', { class: 'btn primary small', type: 'button', id: 'settings-update-install', onClick: () => void runUpdateAction('restart') }, 'Install and restart'))
    } else if (update.status === 'error') {
      controls.push(h('button', { class: 'btn ghost small', type: 'button', id: 'settings-update-retry', onClick: () => void runUpdateAction('retry') }, 'Try again'))
    }
    if (update.status === 'downloading') controls.push(h('span', { class: 'set-value', id: 'settings-update-progress', role: 'status' }, `Downloading ${update.version ?? 'update'} · ${Math.round(update.percent)}%`))
    controls.push(h('button', { class: 'btn ghost small', type: 'button', id: 'check-now', disabled: busy, onClick: () => void runUpdateAction('check') }, update.status === 'checking' ? 'Checking…' : 'Check now'))
    const statusNotes: HTMLElement[] = [h('p', { class: 'hint', id: 'update-status' }, updateStatusLine(update, Date.now()))]
    if (update.status === 'available' && update.mode === 'portable') statusNotes.push(h('p', { class: 'hint' }, 'Portable builds must be downloaded and installed manually.'))
    if (update.status === 'ready') statusNotes.push(h('p', { class: 'hint' }, 'Your sessions reopen after the app restarts.'))
    if (update.status === 'error' && update.error) statusNotes.push(h('p', { class: 'hint', role: 'alert' }, update.error))
    return [
      row('Current version', h('span', { class: 'set-value mono', id: 'settings-version' }, info.version || 'unknown')),
      row('Automatic checks', checkbox('auto-update-toggle', 'Check for updates automatically', settings.autoUpdateCheck, false, setAutoUpdateCheck), h('p', { class: 'hint' }, 'Check for new Dawsha versions in the background.')),
      row(
        'Status',
        h('div', { class: 'set-inline update-settings-actions' }, ...controls),
        ...statusNotes
      )
    ]
  }

  private highlights(state: AppState): HTMLElement[] {
    const current = state.settings.highlights
    const rules = current.rules.map((rule, index) => (index === this.editIndex ? this.editRow() : this.ruleRow(rule, index, current)))
    const atLimit = current.rules.length >= MAX_HIGHLIGHT_RULES
    return [
      row(
        'Highlight lines',
        checkbox('highlights-toggle', 'Highlight matching lines', current.enabled, false, (enabled) =>
          setHighlights({ ...current, enabled })
        ),
        h('p', { class: 'hint' }, 'Lines are matched as they arrive, ignoring case. The first matching rule sets the color.')
      ),
      h('div', { class: 'hl-rules', id: 'highlight-rules' }, ...rules),
      ...(current.rules.length === 0 ? [h('p', { class: 'tool-empty', id: 'highlight-empty' }, 'No rules yet. Add one below or reset to the defaults.')] : []),
      this.renderPreview(current),
      this.ruleForm({
        draft: this.addDraft,
        idPrefix: 'hl-add',
        submitLabel: 'Add rule',
        error: this.addError,
        disabled: atLimit,
        onChange: () => {
          this.addError = null
          document.getElementById('hl-add-error')?.remove()
        },
        onSubmit: () => this.addRule(current)
      }),
      ...(atLimit ? [h('p', { class: 'hint' }, `At most ${MAX_HIGHLIGHT_RULES} rules.`)] : []),
      row(
        'Defaults',
        h(
          'button',
          {
            class: 'btn ghost small',
            type: 'button',
            id: 'highlights-reset',
            disabled: sameRules(current.rules, defaultHighlightRules()),
            onClick: () => {
              this.editIndex = null
              void resetHighlightRules().finally(() => this.refresh())
            }
          },
          'Reset to defaults'
        ),
        h('p', { class: 'hint' }, 'Replaces your rules with the built-in error, warning and success words.')
      )
    ]
  }

  private renderPreview(current: HighlightSettings): HTMLElement {
    const draft = this.editIndex !== null ? this.editDraft : this.addDraft
    const typed = draft.pattern.trim() === '' ? null : this.toRule(draft)
    const kind = currentBundle().theme.kind === 'light' ? 'light' : 'dark'
    const lines = highlightPreview(current.rules, typed).map((line) => {
      const el = h('div', { class: `hl-preview-line${line.draft ? ' draft' : ''}`, 'data-hl': line.color ?? undefined }, line.text)
      if (line.color && current.enabled) {
        el.style.background = highlightBackground(line.color, kind)
        el.style.boxShadow = `inset 3px 0 0 ${highlightTint(line.color)}`
      }
      return el
    })
    this.highlightPreviewEl.replaceChildren(...lines)
    return this.highlightPreviewEl
  }

  private updatePreview(): void {
    if (this.highlightPreviewEl.isConnected) this.renderPreview(store.state.settings.highlights)
  }

  private ruleRow(rule: HighlightRule, index: number, current: HighlightSettings): HTMLElement {
    const swatch = h('span', { class: 'hl-swatch', 'aria-hidden': 'true' })
    swatch.style.background = highlightTint(rule.color)
    return h(
      'div',
      { class: 'set-row hl-rule', 'data-rule': rule.pattern, 'data-color': rule.color },
      h(
        'div',
        { class: 'set-main' },
        h(
          'div',
          { class: 'hl-rule-name' },
          swatch,
          h('code', { class: 'hl-pattern' }, rule.pattern),
          h('span', { class: 'hint' }, `${COLOR_LABELS[rule.color]}${rule.regex === true ? ', regex' : ''}${rule.trigger ? `, ${TRIGGER_NOTES[rule.trigger]}` : ''}`)
        )
      ),
      h(
        'div',
        { class: 'set-control set-inline' },
        h(
          'button',
          {
            class: 'btn ghost small',
            type: 'button',
            id: `hl-edit-${index}`,
            'aria-label': `Edit rule ${rule.pattern}`,
            onClick: () => this.startEdit(rule, index)
          },
          'Edit'
        ),
        h(
          'button',
          {
            class: 'btn ghost small',
            type: 'button',
            id: `hl-remove-${index}`,
            'aria-label': `Remove rule ${rule.pattern}`,
            onClick: () => {
              this.editIndex = null
              setHighlights({ ...current, rules: current.rules.filter((_, i) => i !== index) })
              this.refresh()
            }
          },
          'Remove'
        )
      )
    )
  }

  private editRow(): HTMLElement {
    return this.ruleForm({
      draft: this.editDraft,
      idPrefix: 'hl-edit',
      submitLabel: 'Save',
      error: this.editError,
      disabled: false,
      onChange: () => {
        this.editError = null
        document.getElementById('hl-edit-error')?.remove()
      },
      onSubmit: () => this.saveEdit(store.state.settings.highlights),
      onCancel: () => {
        this.editIndex = null
        this.editError = null
        this.refresh()
      }
    })
  }

  private ruleForm(options: {
    draft: RuleDraft
    idPrefix: string
    submitLabel: string
    error: string | null
    disabled: boolean
    onChange(): void
    onSubmit(): void
    onCancel?: () => void
  }): HTMLElement {
    const { draft, idPrefix, error } = options
    const pattern = h('input', {
      class: `text-input mono${error ? ' invalid' : ''}`,
      type: 'text',
      id: `${idPrefix}-pattern`,
      value: draft.pattern,
      placeholder: draft.regex ? 'Regular expression' : 'Word or phrase',
      'aria-label': 'Rule pattern',
      'aria-invalid': String(error !== null),
      'data-hl-field': '',
      spellcheck: 'false',
      disabled: options.disabled
    })
    pattern.addEventListener('input', () => {
      draft.pattern = pattern.value
      options.onChange()
      this.updatePreview()
    })
    pattern.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') {
        event.preventDefault()
        options.onSubmit()
      } else if (event.key === 'Escape' && options.onCancel) {
        event.preventDefault()
        options.onCancel()
      }
    })
    const color = swatchGroup({
      id: `${idPrefix}-color`,
      label: 'Rule color',
      options: HIGHLIGHT_COLORS.map((value) => ({ value, label: COLOR_LABELS[value] })),
      value: draft.color,
      disabled: options.disabled,
      onChange: (value) => {
        draft.color = value
        this.updatePreview()
      }
    })
    const regex = checkbox(`${idPrefix}-regex`, 'Regex', draft.regex, options.disabled, (value) => {
      draft.regex = value
      pattern.setAttribute('placeholder', value ? 'Regular expression' : 'Word or phrase')
      options.onChange()
      this.updatePreview()
    })
    regex.querySelector('input')?.setAttribute('data-hl-field', '')
    const trigger = h('select', { class: 'field-select hl-trigger', id: `${idPrefix}-trigger`, 'aria-label': 'When a line matches', disabled: options.disabled },
      ...TRIGGER_CHOICES.map(([value, label]) => h('option', { value, selected: (draft.trigger ?? '') === value }, label)))
    trigger.addEventListener('change', () => {
      draft.trigger = trigger.value === 'notify' || trigger.value === 'needs' ? trigger.value : null
    })
    const buttons = [
      h('button', { class: 'btn ghost small', type: 'button', id: `${idPrefix}-submit`, disabled: options.disabled, onClick: () => options.onSubmit() }, options.submitLabel),
      options.onCancel ? h('button', { class: 'btn ghost small', type: 'button', id: `${idPrefix}-cancel`, onClick: () => options.onCancel?.() }, 'Cancel') : null
    ]
    return h(
      'div',
      { class: 'set-row hl-form-row' },
      h(
        'div',
        { class: 'set-main' },
        h('div', { class: 'hl-form' }, pattern, color, regex, h('div', { class: 'hl-trigger-wrap' }, selectMenu(trigger)), ...buttons),
        error ? h('p', { class: 'field-error', id: `${idPrefix}-error`, role: 'alert' }, error) : null
      )
    )
  }

  private addRule(current: HighlightSettings): void {
    const problem = this.problemWith(this.addDraft, current.rules, -1)
    if (problem) {
      this.addError = problem
      this.refresh()
      return
    }
    setHighlights({ ...current, rules: [...current.rules, this.toRule(this.addDraft)] })
    this.addDraft = emptyDraft()
    this.addError = null
    this.refresh()
    document.getElementById('hl-add-pattern')?.focus()
  }

  private startEdit(rule: HighlightRule, index: number): void {
    this.editIndex = index
    this.editDraft = { pattern: rule.pattern, regex: rule.regex === true, color: rule.color, trigger: rule.trigger ?? null }
    this.editError = null
    this.refresh()
    document.getElementById('hl-edit-pattern')?.focus()
  }

  private saveEdit(current: HighlightSettings): void {
    const index = this.editIndex
    if (index === null) return
    const problem = this.problemWith(this.editDraft, current.rules, index)
    if (problem) {
      this.editError = problem
      this.refresh()
      return
    }
    const rules = current.rules.map((rule, i) => (i === index ? this.toRule(this.editDraft) : rule))
    this.editIndex = null
    this.editError = null
    setHighlights({ ...current, rules })
    this.refresh()
  }

  private toRule(draft: RuleDraft): HighlightRule {
    const pattern = draft.pattern.trim()
    const base: HighlightRule = draft.regex ? { pattern, color: draft.color, regex: true } : { pattern, color: draft.color }
    return draft.trigger ? { ...base, trigger: draft.trigger } : base
  }

  private problemWith(draft: RuleDraft, rules: HighlightRule[], skip: number): string | null {
    const invalid = validateRule(draft.pattern, draft.regex)
    if (invalid) return invalid
    const text = draft.pattern.trim().toLowerCase()
    const duplicate = rules.some((rule, i) => i !== skip && (rule.regex === true) === draft.regex && rule.pattern.toLowerCase() === text)
    return duplicate ? 'That rule already exists.' : null
  }

  private changelog(state: AppState): HTMLElement[] {
    const current = state.info.version
    const entries = entriesUpTo(CHANGELOG_ENTRIES, current).sort((a, b) => compareVersions(b.version, a.version))
    const open = this.changelogOpen || state.settingsSection === 'changelog'
    const shown = open ? entries : entries.filter((entry) => entry.version === current).slice(0, 1)
    const toolbar = row(
      "What's new",
      h('div', { class: 'set-inline' },
        h('button', { class: 'btn small', type: 'button', id: 'whats-new', onClick: () => openWhatsNew() }, "Show what's new"),
        entries.length > shown.length || open
          ? h('button', { class: 'btn small', type: 'button', id: 'full-changelog', 'aria-expanded': String(open), 'aria-controls': 'changelog-list', onClick: () => { this.changelogOpen = !open; if (open && store.state.settingsSection === 'changelog') showSettingsSection('about'); this.refresh() } }, open ? 'Hide full changelog' : 'Full changelog')
          : null
      ),
      h('p', { class: 'hint' }, 'The notes for this version. The full changelog lists every release.')
    )
    const list = h(
      'div',
      { class: 'cl-list', id: 'changelog-list' },
      ...shown.map((entry) => {
        const block = entryBlock(entry)
        block.classList.add('cl-entry')
        if (entry.version === current) {
          block.classList.add('current')
          block.querySelector('h3')?.append(h('span', { class: 'cl-current' }, 'current'))
        }
        return block
      })
    )
    return [toolbar, entries.length === 0 ? h('p', { class: 'tool-empty' }, 'No changelog available.') : list]
  }

  private about(state: AppState): HTMLElement[] {
    const { version, userData } = state.info
    const sep = userData.includes('\\') ? '\\' : '/'
    const path = (label: string, value: string, id: string): HTMLElement =>
      row(label, null, h('code', { class: 'set-path', id }, value || 'unknown'))
    return [
      row('Dawsha', h('span', { class: 'set-value mono', id: 'about-version' }, version || 'unknown')),
      row(
        'Links',
        h(
          'div',
          { class: 'set-links' },
          ...LINKS.map((link) =>
            h('button', { class: 'tool-link', type: 'button', id: link.id, onClick: () => openUpdateLink(link.url) }, link.label)
          )
        )
      ),
      row(
        'Data folder',
        h('button', { class: 'btn ghost small', type: 'button', id: 'open-data-folder', disabled: !userData, onClick: () => openDataFolder() }, 'Open data folder'),
        h('code', { class: 'set-path', id: 'about-user-data' }, userData || 'unknown')
      ),
      path('Settings file', userData ? `${userData}${sep}settings.json` : '', 'about-settings-file'),
      path('Usage history', userData ? `${userData}${sep}usage-history.json` : '', 'about-usage-file')
    ]
  }
}
