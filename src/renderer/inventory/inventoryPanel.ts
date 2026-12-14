/**
 * The In this chat tab of the Side panel: a summary row, then cards for the session's to-do list, the connectors
 * it called (with every call), the files it read, edited or created as a tree, the shell commands it ran, and the
 * skills it used. It reads
 * the session log through the main process every few seconds while it is on screen. A card redraws only when its
 * own data or view state changed, and folds in place, so live updates never fight focus, scroll or animation.
 */
import { AGENT_NAMES } from '../../shared/agents'
import { buildHandoff } from '../../shared/inventoryHandoff'
import { ActivityTracker, type ActivityItem } from '../../shared/inventoryActivity'
import { EMPTY_INVENTORY, type ArtifactEntry, type ChatInventory, type PullEntry, type CommandRun, type FileTouch, type InventoryRequest, type SkillUse } from '../../shared/chatInventory'
import { inventorySectionKeys, type InventorySectionKeys } from '../../shared/inventoryKeys'
import { createRefreshGate } from '../../shared/refreshGate'
import { relativeTo, type TouchFilter } from '../../shared/inventoryTree'
import { INVENTORY_SECTIONS, moveInventorySection, nudgeInventorySection, type InventoryDensity, type InventorySection } from '../../shared/sidePanel'
import { dropSlot, isNoMove, slotToIndex } from '../../shared/tabDrag'
import { api } from '../api'
import { isArtifactUrl } from '../../shared/inventoryArtifacts'
import { isPullUrl } from '../../shared/inventoryPulls'
import { openContextMenu, type ContextMenuOptions } from '../components/contextMenu'
import { toast } from '../components/toast'
import type { PaneView } from '../derive'
import { h, icon } from '../dom'
import { startHandoff } from '../handoffActions'
import { openChanges, openSettings, paneHasRepo } from '../actions'
import { insertIntoSession, openInFiles, promptReference } from '../files/filesActions'
import { ICONS } from '../icons'
import { folderOfPane, store } from '../state'
import { timelineRequest } from '../timelineActions'
import { artifactName, artifactsBody } from './artifactsSection'
import { pullName, pullsBody } from './pullsSection'
import { visiblePorts } from '../../shared/devPorts'
import { devPortsStore } from '../devPorts/devPortsStore'
import { portsBody, portsKey } from '../devPorts/portsView'
import { commandsBody, commandsCount } from './commandsSection'
import { continueDialog } from './continueDialog'
import { connectorsBody } from './connectorsSection'
import { fileChanged, filesBody } from './filesSection'
import { helperElapsed, helpersBody } from './helpersSection'
import { InventoryCard } from './inventoryCard'
import { INVENTORY_TEXT } from './inventoryText'
import { sendToSession } from '../sendToSession'
import { agoShort, pullsCount, sendReconnect } from './inventoryModel'
import { skillsBody } from './skillsSection'
import { quiet, todoBody, todoCount } from './todoSection'
import { refreshTodoTools, todoToolsOn } from './todoTools'
import './inventory.css'

const REFRESH_MS = 2000

type Status = 'loading' | 'ok' | 'waiting' | 'no-session' | 'unsupported'

const GLYPHS: Record<InventorySection, string> = { todo: ICONS.toolTodo, connectors: ICONS.toolMcp, files: ICONS.file, commands: ICONS.toolShell, skills: ICONS.navSkills, artifacts: ICONS.layout, pulls: ICONS.branch, helpers: ICONS.toolAgent, ports: ICONS.plug }

export interface InventoryHost {
  /** Sections the person folded, kept in settings. */
  folded(): readonly InventorySection[]
  setFolded(folded: InventorySection[]): void
  /** The order of the cards, top first. */
  order(): readonly InventorySection[]
  setOrder(order: InventorySection[]): void
  /** How tall the rows are, kept in settings. */
  density(): InventoryDensity
  setDensity(density: InventoryDensity): void
}

export class InventoryPanel {
  readonly el = h('div', { class: 'inv-panel', role: 'group', 'aria-label': INVENTORY_TEXT.label })
  private readonly note = h('div', { class: 'inv-note', 'aria-live': 'polite' })
  private readonly summary = h('div', { class: 'inv-summary', role: 'group', 'aria-label': INVENTORY_TEXT.summary })
  private readonly stats = new Map<InventorySection, { value: HTMLElement; el: HTMLButtonElement; pill: HTMLElement }>()
  private readonly cards = new Map<InventorySection, InventoryCard>()
  private readonly footer = h('div', { class: 'inv-footer' }, h('button', { class: 'btn small', type: 'button', id: 'inv-continue', onClick: () => void this.continueInNewSession() }, INVENTORY_TEXT.continueLabel))
  private readonly dropLine = h('div', { class: 'inv-drop-line', 'aria-hidden': 'true', hidden: true })
  private readonly announcer = h('div', { class: 'sr-only', role: 'status', 'aria-live': 'polite' })
  private drag: { id: InventorySection; pointerId: number; startY: number; active: boolean; slot: number } | null = null
  private suppressClick = false
  private drawn = false
  private view: PaneView | null = null
  private paneId = ''
  private requestKey = ''
  /** The pane and session last on screen, kept while hidden so coming back does not start over. */
  private shownPaneId = ''
  private shownRequestKey = ''
  private version: string | undefined
  private inventory: ChatInventory = EMPTY_INVENTORY
  private keys: InventorySectionKeys = inventorySectionKeys(EMPTY_INVENTORY)
  private status: Status = 'loading'
  private truncated = false
  private timer: ReturnType<typeof setInterval> | null = null
  private readonly gate = createRefreshGate()
  private openConnector = ''
  private openHelper = ''
  private tick: ReturnType<typeof setInterval> | null = null
  private allCalls = new Set<string>()
  private filter: TouchFilter = 'all'
  private closedFolders = new Set<string>()
  private allCommands = false
  private earlierPulls = false
  private portsHeld = false
  private stopPorts: (() => void) | null = null
  /** What moved since the last draw, for the live activity motion. */
  private readonly activity = new ActivityTracker()

  constructor(private readonly host: InventoryHost) {
    for (const id of INVENTORY_SECTIONS) {
      const value = h('span', { class: 'inv-stat-value' }, '0')
      const pill = h('span', { class: 'inv-stat-pill', hidden: true })
      const el = h(
        'button',
        { class: `inv-stat inv-stat-${id}`, type: 'button', title: INVENTORY_TEXT.statTitle(INVENTORY_TEXT.sections[id]), 'data-inv-stat': id, onClick: () => this.goTo(id) },
        h('span', { class: `inv-stat-icon inv-icon-${id}`, 'aria-hidden': 'true' }, icon(GLYPHS[id])),
        value,
        h('span', { class: 'inv-stat-label' }, INVENTORY_TEXT.stats[id]),
        pill
      )
      this.stats.set(id, { value, el, pill })
      this.summary.append(el)
      const card = new InventoryCard(id, INVENTORY_TEXT.sections[id], GLYPHS[id], () => this.toggleSection(id))
      this.cards.set(id, card)
      this.wireCard(id, card)
    }
    this.el.append(this.note, this.summary, ...[...this.cards.values()].map((card) => card.el), this.footer, this.dropLine, this.announcer)
  }

  /** Called on every state change while the tab is on screen; starts reading the log the first time. */
  show(view: PaneView): void {
    this.view = view
    const requestKey = JSON.stringify(this.request())
    if (view.pane.id !== this.paneId || requestKey !== this.requestKey) {
      // Coming back to the same chat (from Files, say) keeps what it showed, its filter and its folds; it only rereads.
      const returning = view.pane.id === this.shownPaneId && requestKey === this.shownRequestKey
      if (view.pane.id !== this.shownPaneId) this.resetView()
      this.shownPaneId = view.pane.id
      this.shownRequestKey = requestKey
      this.paneId = view.pane.id
      this.requestKey = requestKey
      this.gate.invalidate()
      if (!returning) {
        this.version = undefined
        this.status = 'loading'
        this.setInventory(EMPTY_INVENTORY)
      }
      void this.refresh()
    }
    if (!this.timer) this.timer = setInterval(() => void this.refresh(), REFRESH_MS)
    if (!this.tick) this.tick = setInterval(() => this.tickElapsed(), 1000)
    this.draw()
  }

  hide(): void {
    this.holdPorts(false)
    if (this.timer) clearInterval(this.timer)
    this.timer = null
    if (this.tick) clearInterval(this.tick)
    this.tick = null
    this.gate.invalidate()
    this.paneId = ''
    this.requestKey = ''
    this.view = null
  }

  private resetView(): void {
    this.openConnector = ''
    this.openHelper = ''
    this.allCalls = new Set()
    this.filter = 'all'
    this.closedFolders = new Set()
    this.allCommands = false
    this.earlierPulls = false
    this.activity.reset()
    for (const card of this.cards.values()) card.reset()
  }

  private setInventory(inventory: ChatInventory): void {
    this.inventory = inventory
    this.keys = inventorySectionKeys(inventory)
  }

  private folder(): string | null {
    return this.view ? folderOfPane(store.state, this.view.pane) : null
  }

  private request(): InventoryRequest | null {
    const request = this.view ? timelineRequest(this.view.pane.id) : null
    if (!request?.sessionId) return null
    return { agent: request.agent, sessionId: request.sessionId, folder: request.folder }
  }

  private async refresh(): Promise<void> {
    if (document.hidden || !this.view) return
    const paneId = this.paneId
    const request = this.request()
    if (!request) {
      this.status = timelineRequest(paneId) === null ? 'unsupported' : 'waiting'
      this.draw()
      return
    }
    const token = this.gate.begin()
    if (token === null) return
    const result = await api.inventory.read({ ...request, version: this.version }).catch(() => null)
    this.gate.end(token)
    if (!this.gate.current(token) || paneId !== this.paneId || !result) return
    if (result.status === 'ok') {
      this.version = result.version
      this.truncated = result.truncated
      this.status = 'ok'
      this.setInventory(result.inventory)
    } else if (result.status !== 'unchanged') {
      this.status = result.status
      this.setInventory(EMPTY_INVENTORY)
    }
    this.draw()
  }

  private draw(): void {
    const view = this.view
    if (!view) return
    const note = this.noteText(view)
    const hint = this.status === 'waiting' || this.status === 'no-session' ? INVENTORY_TEXT.stuckHint : ''
    if (this.note.dataset.text !== note + hint) {
      this.note.dataset.text = note + hint
      this.note.replaceChildren(...(note ? [quiet(note)] : []), ...(hint ? [h('p', { class: 'inv-hint' }, hint)] : []))
    }
    this.el.classList.toggle('inv-compact', this.host.density() === 'compact')
    const ready = this.status === 'ok'
    this.summary.hidden = !ready
    this.footer.hidden = !ready || !this.agentIsKnown()
    for (const card of this.cards.values()) card.el.hidden = !ready
    this.holdPorts(ready)
    if (!ready) return
    this.applyOrder(this.drawn)
    this.drawn = true
    const folded = this.host.folded()
    for (const [id, card] of this.cards) card.setFolded(folded.includes(id))
    this.drawSummary()
    this.drawCards()
    this.showActivity()
  }

  private wireCard(id: InventorySection, card: InventoryCard): void {
    card.grip.addEventListener('pointerdown', (event) => this.onGripDown(id, card, event))
    card.grip.addEventListener('pointermove', (event) => this.onGripMove(card, event))
    card.grip.addEventListener('pointerup', (event) => this.onGripUp(event))
    card.grip.addEventListener('pointercancel', () => this.endDrag())
    card.grip.addEventListener('keydown', (event) => this.onGripKey(id, event))
    card.grip.addEventListener('click', (event) => this.onGripClick(id, card, event))
    card.more.addEventListener('click', () => this.openCardMenu(id, card, null))
    card.bar.addEventListener('contextmenu', (event) => {
      event.preventDefault()
      this.openCardMenu(id, card, event.clientX || event.clientY ? event : null)
    })
  }

  private onGripDown(id: InventorySection, card: InventoryCard, event: PointerEvent): void {
    if (event.button !== 0) return
    event.preventDefault()
    this.drag = { id, pointerId: event.pointerId, startY: event.clientY, active: false, slot: 0 }
    card.grip.setPointerCapture(event.pointerId)
  }

  private onGripMove(card: InventoryCard, event: PointerEvent): void {
    const drag = this.drag
    if (!drag || drag.pointerId !== event.pointerId) return
    if (!drag.active) {
      if (Math.abs(event.clientY - drag.startY) < 4) return
      drag.active = true
      card.el.classList.add('inv-dragging')
      this.el.classList.add('inv-reordering')
      document.addEventListener('keydown', this.onDragKey, true)
    }
    const order = this.host.order()
    const rects = order.map((id) => (this.cards.get(id) as InventoryCard).el.getBoundingClientRect())
    drag.slot = dropSlot(rects.map((rect) => rect.top + rect.height / 2), event.clientY)
    if (isNoMove(order.indexOf(drag.id), drag.slot)) {
      this.dropLine.hidden = true
      return
    }
    const edge = drag.slot === 0 ? rects[0].top - 4 : drag.slot === rects.length ? rects[rects.length - 1].bottom + 4 : (rects[drag.slot - 1].bottom + rects[drag.slot].top) / 2
    this.dropLine.style.top = `${edge - this.el.getBoundingClientRect().top}px`
    this.dropLine.hidden = false
  }

  private onGripUp(event: PointerEvent): void {
    const drag = this.drag
    if (!drag || drag.pointerId !== event.pointerId) return
    const { id, slot, active } = drag
    this.endDrag()
    if (!active) return
    const order = this.host.order()
    const from = order.indexOf(id)
    if (!isNoMove(from, slot)) this.commitOrder(moveInventorySection(order, id, slotToIndex(from, slot)), id)
  }

  private readonly onDragKey = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    this.endDrag()
  }

  /** Ends a drag; the click the browser sends after a real drag is ignored, so dragging never folds the card. */
  private endDrag(): void {
    const drag = this.drag
    this.drag = null
    this.dropLine.hidden = true
    this.el.classList.remove('inv-reordering')
    document.removeEventListener('keydown', this.onDragKey, true)
    if (!drag) return
    this.cards.get(drag.id)?.el.classList.remove('inv-dragging')
    if (drag.active) {
      this.suppressClick = true
      setTimeout(() => { this.suppressClick = false }, 0)
    }
  }

  /** A pointer click on the handle folds the card like its header; Enter or Space on it opens the card menu. */
  private onGripClick(id: InventorySection, card: InventoryCard, event: MouseEvent): void {
    if (this.suppressClick) return
    if (event.detail === 0) this.openCardMenu(id, card, null)
    else this.toggleSection(id)
  }

  private onGripKey(id: InventorySection, event: KeyboardEvent): void {
    if (!event.altKey || (event.key !== 'ArrowUp' && event.key !== 'ArrowDown')) return
    event.preventDefault()
    event.stopPropagation()
    this.commitOrder(nudgeInventorySection(this.host.order(), id, event.key === 'ArrowUp' ? -1 : 1), id)
  }

  private openCardMenu(id: InventorySection, card: InventoryCard, at: MouseEvent | null): void {
    const order = this.host.order()
    const index = order.indexOf(id)
    const rect = card.more.getBoundingClientRect()
    const isDefault = order.every((entry, i) => entry === INVENTORY_SECTIONS[i])
    const density = this.host.density()
    openContextMenu({
      x: at?.clientX ?? rect.left,
      y: at?.clientY ?? rect.bottom,
      anchor: at ? undefined : rect,
      label: INVENTORY_TEXT.cardActions(INVENTORY_TEXT.sections[id]),
      returnFocus: card.grip,
      entries: [
        { label: INVENTORY_TEXT.moveUp, disabled: index === 0, run: () => this.commitOrder(nudgeInventorySection(order, id, -1), id) },
        { label: INVENTORY_TEXT.moveDown, disabled: index === order.length - 1, run: () => this.commitOrder(nudgeInventorySection(order, id, 1), id) },
        { label: INVENTORY_TEXT.moveTop, disabled: index === 0, run: () => this.commitOrder(moveInventorySection(order, id, 0), id) },
        'separator',
        { label: INVENTORY_TEXT.resetOrder, disabled: isDefault, run: () => this.commitOrder([...INVENTORY_SECTIONS], null) },
        'separator',
        { label: INVENTORY_TEXT.useDensity(INVENTORY_TEXT.densities[density === 'compact' ? 'comfortable' : 'compact'] ?? ''), run: () => this.setDensity(density === 'compact' ? 'comfortable' : 'compact') }
      ]
    })
  }

  private setDensity(density: InventoryDensity): void {
    this.host.setDensity(density)
    this.el.classList.toggle('inv-compact', density === 'compact')
  }

  /** Saves a new order, moves the cards and tiles to it, keeps focus on the handle that moved, and says where the card went. */
  private commitOrder(next: InventorySection[], moved: InventorySection | null): void {
    this.host.setOrder(next)
    this.applyOrder(true)
    if (moved) {
      this.cards.get(moved)?.grip.focus({ preventScroll: true })
      this.say(INVENTORY_TEXT.moved(INVENTORY_TEXT.sections[moved], next.indexOf(moved) + 1, next.length))
    } else this.say(INVENTORY_TEXT.orderReset)
  }

  private say(text: string): void {
    this.announcer.textContent = this.announcer.textContent === text ? `${text} ` : text
  }

  /**
   * Puts the summary tiles and the cards in the saved order. With the live activity motion on, each one slides from
   * where it was (a transform only, so it never touches the rows' own entrance animations).
   */
  private applyOrder(animate: boolean): void {
    const order = this.host.order()
    const cards = order.map((id) => (this.cards.get(id) as InventoryCard).el)
    const tiles = order.map((id) => (this.stats.get(id) as { el: HTMLElement }).el)
    const shownCards = [...this.el.querySelectorAll(':scope > .inv-card')]
    const shownTiles = [...this.summary.children]
    if (cards.every((el, i) => shownCards[i] === el) && tiles.every((el, i) => shownTiles[i] === el)) return
    const all = [...tiles, ...cards]
    const first = animate && this.motion() ? new Map(all.map((el) => [el, el.getBoundingClientRect()])) : null
    const active = document.activeElement instanceof HTMLElement && this.el.contains(document.activeElement) ? document.activeElement : null
    this.summary.append(...tiles)
    this.footer.before(...cards)
    if (active && document.activeElement !== active) active.focus({ preventScroll: true })
    if (!first) return
    for (const el of all) {
      const before = first.get(el) as DOMRect
      const after = el.getBoundingClientRect()
      const dx = before.left - after.left
      const dy = before.top - after.top
      if (dx !== 0 || dy !== 0) el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration: 220, easing: 'cubic-bezier(.23, 1, .32, 1)' })
    }
  }

  /** A small "14 in progress" beside the To-do tile's label, only while some steps are under way. */
  private drawActivePill(active: number): void {
    const pill = this.stats.get('todo')?.pill
    if (!pill) return
    const text = active > 0 ? INVENTORY_TEXT.inProgress(active) : ''
    if (pill.textContent !== text) pill.textContent = text
    pill.hidden = active === 0
  }

  private drawSummary(): void {
    const { plan, connectors, files, skills, artifacts, pulls, helpers, commands } = this.inventory
    const done = plan.steps.filter((step) => step.status === 'completed').length
    this.drawActivePill(plan.steps.filter((step) => step.status === 'in_progress').length)
    const values: Record<InventorySection, string> = {
      todo: plan.steps.length ? `${done}/${plan.steps.length}` : '-',
      connectors: String(connectors.reduce((sum, entry) => sum + entry.count, 0)),
      files: String(files.length),
      commands: String(commands.count),
      skills: String(skills.length),
      artifacts: String(artifacts.length),
      pulls: String(pulls.length),
      helpers: String(helpers.filter((helper) => helper.status === 'running').length),
      ports: String(this.portCount())
    }
    for (const [id, stat] of this.stats) {
      if (stat.value.textContent !== values[id]) stat.value.textContent = values[id]
      stat.el.classList.toggle('empty', values[id] === '0' || values[id] === '-')
    }
  }

  private drawCards(): void {
    const { plan, connectors, files, skills, failedServers, artifacts, pulls, helpers, commands } = this.inventory
    const folder = this.folder() ?? ''
    const home = store.state.info.home
    const card = (id: InventorySection): InventoryCard => this.cards.get(id) as InventoryCard
    card('todo').setCount(todoCount(plan))
    const agent = this.view?.agent ?? 'claude'
    // An empty Claude list asks whether the to-do switches are on (cached, at most every 30 s) and redraws if that changed.
    if (agent === 'claude' && plan.steps.length === 0) refreshTodoTools(() => this.draw())
    card('todo').setBody(`${agent}\u0000${todoToolsOn()}\u0000${this.keys.todo}`, () => todoBody(plan, agent))
    this.drawConnectors(card('connectors'), connectors, failedServers)
    card('files').setCount(files.length ? String(files.length) : '')
    card('files').setBody(JSON.stringify([this.keys.files, this.filter, [...this.closedFolders], folder, home, paneHasRepo(this.paneId)]), () =>
      filesBody(files, folder, home, { filter: this.filter, closed: this.closedFolders }, {
        setFilter: (filter) => { this.filter = filter; this.draw() },
        toggleFolder: (path) => this.toggleFolder(path),
        open: (touch) => this.openFile(touch),
        openLabel: (touch) => (this.canShowChanges(touch) ? INVENTORY_TEXT.showChanges : this.inProject(touch.path) !== null ? INVENTORY_TEXT.openInFiles : null),
        menu: (touch, at, returnFocus) => this.fileMenu(touch, at, returnFocus)
      })
    )
    card('commands').setCount(commandsCount(commands))
    card('commands').setBody(JSON.stringify([this.keys.commands, this.allCommands]), () =>
      commandsBody(commands, this.allCommands, {
        showAll: () => { this.allCommands = true; this.draw() },
        menu: (run, anchor) => this.commandMenu(run, anchor)
      })
    )
    card('skills').setCount(skills.length ? String(skills.length) : '')
    card('skills').setBody(this.keys.skills, () => skillsBody(skills, { menu: (skill, anchor) => this.skillMenu(skill, anchor) }))
    card('helpers').setCount(helpers.length ? INVENTORY_TEXT.helperCount(helpers.filter((helper) => helper.status === 'running').length, helpers.length) : '')
    card('helpers').setBody(JSON.stringify([this.keys.helpers, this.openHelper]), () =>
      helpersBody(helpers, { open: this.openHelper }, { toggle: (id) => { this.openHelper = this.openHelper === id ? '' : id; this.draw() } })
    )
    card('artifacts').setCount(artifacts.length ? String(artifacts.length) : '')
    card('artifacts').setBody(JSON.stringify([this.keys.artifacts, folder]), () =>
      artifactsBody(artifacts, { open: (artifact) => this.openArtifact(artifact), menu: (artifact, anchor) => this.artifactMenu(artifact, anchor) })
    )
    this.drawPulls(card('pulls'), pulls)
    this.drawPorts(card('ports'))
  }

  private portScope(): { tabIds: ReadonlySet<string> } {
    return { tabIds: new Set(this.view?.pane.tabs.map((tab) => tab.id) ?? []) }
  }

  /** Ports this session's terminals hold, counting only the ones the noise setting shows. */
  private portCount(): number {
    const result = devPortsStore.result
    const scope = this.portScope()
    return result?.ok ? visiblePorts(result.ports, store.state.settings.showAllPorts).filter((port) => port.tabId !== null && scope.tabIds.has(port.tabId)).length : 0
  }

  private drawPorts(card: InventoryCard): void {
    const count = this.portCount()
    card.setCount(count > 0 ? String(count) : '')
    const scope = this.portScope()
    card.setBody(portsKey(store.state, scope), () => portsBody(store.state, scope, { empty: INVENTORY_TEXT.noPorts, emptyHint: INVENTORY_TEXT.noPortsHint }))
  }

  /** Reads ports only while the cards are on screen. */
  private holdPorts(on: boolean): void {
    if (on === this.portsHeld) return
    this.portsHeld = on
    this.stopPorts?.()
    this.stopPorts = on ? devPortsStore.listen(() => this.draw()) : null
    devPortsStore.hold(on)
  }

  private drawConnectors(card: InventoryCard, connectors: ChatInventory['connectors'], failed: ChatInventory['failedServers']): void {
    card.setCount(connectors.length ? String(connectors.length) : '')
    card.setWarn(failed.length > 0 ? INVENTORY_TEXT.someNotConnected(failed.length) : '')
    card.setBody(JSON.stringify([this.keys.connectors, this.openConnector, [...this.allCalls]]), () =>
      connectorsBody(connectors, { open: this.openConnector, all: this.allCalls }, {
        toggle: (key) => { this.openConnector = this.openConnector === key ? '' : key; this.draw() },
        showAll: (key) => { this.allCalls = new Set([...this.allCalls, key]); this.draw() },
        reconnect: () => sendReconnect(this.paneId, sendToSession, (message) => toast(message)),
        manage: () => openSettings('mcp')
      }, failed)
    )
  }

  private drawPulls(card: InventoryCard, pulls: ChatInventory['pulls']): void {
    card.setCount(pullsCount(pulls))
    card.setBody(this.keys.pulls, () =>
      pullsBody(pulls, { earlierOpen: this.earlierPulls }, {
        open: (pull) => this.openPull(pull),
        menu: (pull, anchor) => this.pullMenu(pull, anchor),
        setEarlier: (open) => { this.earlierPulls = open }
      })
    )
  }

  /**
   * Shows the agent at work: new rows slide in, rows whose numbers changed glow, both keep a fading live dot for
   * a few seconds, and summary numbers that changed bump. The tracker always runs, so turning the setting on
   * later does not replay old changes; only the classes depend on the setting and on reduced motion.
   */
  private showActivity(): void {
    const rows = [...this.cards.values()].flatMap((card) => card.items().map((el) => ({ el, key: `${card.id}:${el.dataset.invItem}` })))
    const stats = [...this.stats].map(([id, stat]) => ({ el: stat.value, key: `stat:${id}`, sig: stat.value.textContent ?? '' }))
    const items: ActivityItem[] = [...rows.map(({ el, key }) => ({ key, sig: el.dataset.invSig ?? '' })), ...stats.map(({ key, sig }) => ({ key, sig }))]
    const activity = this.activity.observe(items, Date.now())
    if (!this.motion()) return
    for (const { el, key } of rows) {
      if (activity.enter.has(key)) restart(el, 'inv-enter')
      else if (activity.pulse.has(key)) restart(el, 'inv-pulse')
      const left = activity.live.get(key)
      if (left === undefined) el.classList.remove('inv-live')
      else if (!el.classList.contains('inv-live')) {
        // Set once per element: changing it mid-way would make the dot's fade jump.
        el.style.setProperty('--inv-live-ms', `${left}ms`)
        el.classList.add('inv-live')
      }
    }
    for (const { el, key } of stats) if (activity.pulse.has(key)) restart(el, 'inv-bump')
  }

  /** The live activity setting, and never with reduced motion. */
  private motion(): boolean {
    return store.state.settings.liveActivityMotion && !window.matchMedia('(prefers-reduced-motion: reduce)').matches
  }

  private noteText(view: PaneView): string {
    const agent = view.agent
    if (this.status === 'unsupported') return INVENTORY_TEXT.unsupported(agent === 'shell' ? 'shell sessions' : AGENT_NAMES[agent])
    if (this.status === 'waiting') return INVENTORY_TEXT.waiting
    if (this.status === 'no-session') return INVENTORY_TEXT.noSession
    if (this.status === 'loading') return INVENTORY_TEXT.reading
    return this.truncated ? INVENTORY_TEXT.truncated : ''
  }

  private toggleSection(id: InventorySection): void {
    const folded = this.host.folded()
    const next = folded.includes(id) ? folded.filter((entry) => entry !== id) : [...folded, id]
    this.cards.get(id)?.setFolded(next.includes(id))
    this.host.setFolded(next)
  }

  /** A summary tile opens its card and brings it into view. */
  private goTo(id: InventorySection): void {
    if (this.host.folded().includes(id)) this.toggleSection(id)
    this.cards.get(id)?.reveal()
  }

  private toggleFolder(path: string): void {
    const closed = new Set(this.closedFolders)
    if (closed.has(path)) closed.delete(path)
    else closed.add(path)
    this.closedFolders = closed
    this.draw()
  }

  /** The path Files and the prompt know a file by: relative inside the session folder, else null. */
  private inProject(path: string): string | null {
    const folder = this.folder()
    const relative = folder ? relativeTo(folder, path) : null
    return relative === null || relative === '' ? null : relative
  }

  /** A file this session changed whose change git can show: in the project, in a repository. */
  private canShowChanges(touch: FileTouch): boolean {
    return fileChanged(touch) && this.inProject(touch.path) !== null && paneHasRepo(this.paneId)
  }

  /** A click shows what the session changed in the file, over the chat; a file it only read opens in Files. */
  private openFile(touch: FileTouch): void {
    if (this.canShowChanges(touch)) this.showChanges(touch)
    else this.openInFiles(touch)
  }

  private showChanges(touch: FileTouch): void {
    // Opened to look at what the chat did; committing stays one click away in the window.
    void openChanges(this.paneId, touch.path, { scope: 'session', focusEditedAt: touch.lastAt, mode: 'inspect' })
  }

  /** Files opens with a way back to this chat in its header. */
  private openInFiles(touch: FileTouch): void {
    const view = this.view
    const folder = this.folder()
    const path = this.inProject(touch.path)
    if (view && folder && path) openInFiles({ projectId: view.pane.projectId, folder }, path, { from: { paneId: view.pane.id, label: view.title } })
  }

  private copy(text: string): void {
    void api.writeClipboard(text).then(() => toast(INVENTORY_TEXT.copied, 'info'), () => toast(INVENTORY_TEXT.copyFailed))
  }

  private fileMenu(touch: FileTouch, at: { x: number; y: number; anchor?: DOMRect }, returnFocus: HTMLElement): void {
    const path = this.inProject(touch.path)
    const name = touch.path.split(/[\\/]/).pop() ?? touch.path
    openContextMenu({
      ...at,
      label: INVENTORY_TEXT.fileActions(name),
      returnFocus,
      entries: [
        { label: INVENTORY_TEXT.showChanges, disabled: !this.canShowChanges(touch), run: () => this.showChanges(touch) },
        { label: INVENTORY_TEXT.openInFiles, disabled: path === null, run: () => this.openInFiles(touch) },
        { label: INVENTORY_TEXT.addToPrompt, run: () => void insertIntoSession(this.paneId, promptReference(path ?? touch.path)) },
        { label: INVENTORY_TEXT.copyPath, run: () => this.copy(touch.path) }
      ]
    })
  }

  /** Counts the running helpers' elapsed time up in place, so a second passing never redraws the card. */
  private tickElapsed(): void {
    const now = Date.now()
    for (const el of this.el.querySelectorAll<HTMLElement>('[data-helper-start]')) {
      const text = helperElapsed(Number(el.dataset.helperStart), now)
      if (el.textContent !== text) el.textContent = text
    }
    for (const el of this.el.querySelectorAll<HTMLElement>('[data-inv-ago]')) {
      const text = agoShort(Number(el.dataset.invAgo), now)
      if (el.textContent !== text) el.textContent = text
    }
  }

  private agentIsKnown(): boolean {
    return this.view !== null && this.view.agent !== 'shell'
  }

  /** Builds a handoff message from the inventory, shows it for editing, then starts the same agent on it in this folder. */
  private async continueInNewSession(): Promise<void> {
    const view = this.view
    const folder = this.folder()
    if (!view || !folder || view.agent === 'shell') return
    const agent = view.agent
    const text = await continueDialog(AGENT_NAMES[agent], buildHandoff(this.inventory, { folder, agentName: AGENT_NAMES[agent] }))
    if (text === null) return
    await startHandoff(view.pane.id, agent, text, agent).catch(() => toast(INVENTORY_TEXT.continueFailed))
  }

  private openArtifact(artifact: ArtifactEntry): void {
    if (isArtifactUrl(artifact.url)) void api.openExternal(artifact.url).catch(() => toast(INVENTORY_TEXT.openFailed))
  }

  private artifactMenu(artifact: ArtifactEntry, anchor: HTMLElement): void {
    const rect = anchor.getBoundingClientRect()
    const inside = artifact.file ? this.inProject(artifact.file) : null
    const entries: ContextMenuOptions['entries'] = [
      ...(isArtifactUrl(artifact.url) ? [{ label: INVENTORY_TEXT.copyLink, run: () => this.copy(artifact.url) }] : []),
      ...(inside ? [{ label: INVENTORY_TEXT.openFile, run: () => this.view && openInFiles({ projectId: this.view.pane.projectId, folder: this.folder() ?? '' }, inside) }] : [])
    ]
    if (entries.length === 0) return
    openContextMenu({ x: rect.left, y: rect.bottom, anchor: rect, label: INVENTORY_TEXT.artifactActions(artifactName(artifact)), returnFocus: anchor, entries })
  }

  private openPull(pull: PullEntry): void {
    if (isPullUrl(pull.url)) void api.openExternal(pull.url).catch(() => toast(INVENTORY_TEXT.openFailed))
  }

  private pullMenu(pull: PullEntry, anchor: HTMLElement): void {
    if (!isPullUrl(pull.url)) return
    const rect = anchor.getBoundingClientRect()
    openContextMenu({
      x: rect.left, y: rect.bottom, anchor: rect, label: INVENTORY_TEXT.pullActions(pullName(pull)), returnFocus: anchor,
      entries: [{ label: INVENTORY_TEXT.openInBrowser, run: () => this.openPull(pull) }, { label: INVENTORY_TEXT.copyLink, run: () => this.copy(pull.url) }]
    })
  }

  private skillMenu(skill: SkillUse, anchor: HTMLElement): void {
    const rect = anchor.getBoundingClientRect()
    const inside = skill.path ? this.inProject(skill.path) : null
    const entries: ContextMenuOptions['entries'] = [
      ...(inside ? [{ label: INVENTORY_TEXT.openInFiles, run: () => this.view && openInFiles({ projectId: this.view.pane.projectId, folder: this.folder() ?? '' }, inside) }] : []),
      ...(skill.path ? [{ label: INVENTORY_TEXT.copySkillPath, run: () => this.copy(skill.path as string) }] : []),
      { label: INVENTORY_TEXT.copySkillName, run: () => this.copy(skill.name) }
    ]
    openContextMenu({ x: rect.left, y: rect.bottom, anchor: rect, label: INVENTORY_TEXT.skillActions(skill.name), returnFocus: anchor, entries })
  }

  private commandMenu(run: CommandRun, anchor: HTMLElement): void {
    const rect = anchor.getBoundingClientRect()
    openContextMenu({
      x: rect.left,
      y: rect.bottom,
      anchor: rect,
      label: INVENTORY_TEXT.commandActions,
      returnFocus: anchor,
      entries: [{ label: INVENTORY_TEXT.copyCommand, run: () => this.copy(run.text) }]
    })
  }
}

/** Plays a one-shot animation again, even when the element still has its class from the last time. The keyframes share the class name. */
function restart(el: HTMLElement, cls: 'inv-enter' | 'inv-pulse' | 'inv-bump'): void {
  el.classList.remove(cls)
  void el.offsetWidth
  el.classList.add(cls)
  const done = (event: AnimationEvent): void => {
    if (event.target !== el || event.animationName !== cls) return
    el.classList.remove(cls)
    el.removeEventListener('animationend', done)
  }
  el.addEventListener('animationend', done)
}
