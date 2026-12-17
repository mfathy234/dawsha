import { addWidget, applyPreset, BOARD_WIDGET_IDS, clampSize, defaultHomeLayout, GRID_COLUMNS, hiddenWidgets, HOME_PRESETS, moveWidget, removeWidget, resizeWidget, rowsFor, spanFor, WIDGETS, type BoardWidgetId, type HomeLayout, type WidgetId } from '../../shared/homeLayout'
import { countSessionStates, sessionState } from '../../shared/sessionState'
import { saveSettings } from '../actions'
import { derivePanes } from '../derive'
import { h, icon } from '../dom'
import { ICONS } from '../icons'
import { store, type AppState } from '../state'
import { BOARD_FACTORY } from './homeBoardWidgets'
import { WIDGET_FACTORY, type HomeWidgetView } from './homeWidgets'
import { toast } from './toast'
import './homeView.css'

const PAINT_MS = 400
const ROW_PX = { comfortable: 64, compact: 52 } as const
const GAP_PX = { comfortable: 16, compact: 10 } as const
const WIDGET_ICON: Record<WidgetId, string> = {
  brief: ICONS.layout, summary: ICONS.navBrief, week: ICONS.chart, focus: ICONS.timer, needs: ICONS.bell, sessions: ICONS.terminal, projects: ICONS.folder,
  todo: ICONS.circleCheck, recap: ICONS.history, prs: ICONS.prOpen, usage: ICONS.bolt, resume: ICONS.replay, scheduled: ICONS.calendar, actions: ICONS.navViews, ports: ICONS.plug,
  welcome: ICONS.layout, limits: ICONS.bolt, day: ICONS.timer, pr: ICONS.prOpen, upnext: ICONS.calendar, pip: ICONS.circleCheck, tokens: ICONS.chart
}

interface Card {
  el: HTMLElement
  head: HTMLElement
  size: HTMLElement
  view: HomeWidgetView
}

const reducedMotion = (): boolean => window.matchMedia('(prefers-reduced-motion: reduce)').matches

function greeting(now: number): string {
  const hour = new Date(now).getHours()
  return hour < 5 ? 'Working late' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening'
}

function saveLayout(layout: HomeLayout): void {
  store.set(state => ({ ...state, settings: { ...state.settings, homeLayout: layout } }))
  void saveSettings({ homeLayout: layout })
}

/** Home: a full-width 12-column dashboard the owner arranges: drag to move, drag a corner to resize, presets, add and remove. */
export class HomeViewComponent {
  readonly el = h('main', { class: 'home-view', 'aria-label': 'Home', hidden: true })
  private readonly title = h('h1', { class: 'page-title' })
  private readonly subtitle = h('p', { class: 'page-subtitle' })
  private readonly pulse = h('div', { class: 'home-pulse', 'aria-label': 'Right now' })
  private readonly clock = h('span', { class: 'home-clock' })
  private readonly customize = h('button', { type: 'button', class: 'btn ghost', 'aria-pressed': 'false', onClick: () => this.setEditing(!this.editing) }, icon(ICONS.layout), 'Customize') as HTMLButtonElement
  private readonly onStart = h('input', { type: 'checkbox' }) as HTMLInputElement
  private readonly presets = h('div', { class: 'home-presets', role: 'group', 'aria-label': 'Start from a layout' })
  private readonly density = h('div', { class: 'home-seg', role: 'group', 'aria-label': 'Density' })
  private readonly gallery = h('div', { class: 'home-gallery', role: 'list', 'aria-label': 'Widgets you can add' })
  private readonly editBar = h('section', { class: 'home-editbar', 'aria-label': 'Customize Home', hidden: true })
  private readonly grid = h('div', { class: 'home-grid' })
  private readonly status = h('div', { class: 'sr-only', role: 'status', 'aria-live': 'polite' })
  private readonly cards = new Map<WidgetId, Card>()
  private layout: HomeLayout | null = null
  /** The order shown while a card is being dragged, before the drop saves it. */
  private preview: HomeLayout | null = null
  private columns = GRID_COLUMNS
  private editing = false
  private visible = false
  private timer = 0
  private lastPaint = 0

  constructor() {
    this.onStart.addEventListener('change', () => saveLayout({ ...this.current(), openOnStart: this.onStart.checked }))
    this.editBar.append(
      h('div', { class: 'home-editbar-row' },
        h('div', { class: 'home-editbar-group' }, h('span', { class: 'home-editbar-label' }, 'Layout'), this.presets),
        h('div', { class: 'home-editbar-group' }, h('span', { class: 'home-editbar-label' }, 'Density'), this.density),
        h('label', { class: 'home-check' }, this.onStart, 'Open Home at start'),
        h('span', { class: 'spacer' }),
        h('button', { type: 'button', class: 'btn ghost small', onClick: () => this.reset() }, icon(ICONS.refresh), 'Reset'),
        h('button', { type: 'button', class: 'btn primary small', onClick: () => this.setEditing(false) }, icon(ICONS.check), 'Done')),
      h('p', { class: 'home-editbar-hint' }, 'Drag a card to move it and drag its corner to resize. With the keyboard, focus a card’s handle: arrows move it, Shift+arrows resize it.'),
      h('div', { class: 'home-editbar-group column' }, h('span', { class: 'home-editbar-label' }, 'Add widgets'), this.gallery))
    this.el.append(
      h('header', { class: 'page-header home-header' }, h('div', { class: 'page-header-copy' }, this.title, this.subtitle), this.pulse, h('div', { class: 'page-actions' }, this.clock, this.customize)),
      this.editBar, this.grid, this.status)
    this.el.addEventListener('keydown', event => { if (event.key === 'Escape' && this.editing && !document.body.classList.contains('dragging-ui')) { event.stopPropagation(); this.setEditing(false) } })
    // The grid reflows to 6 columns, then 1, as the window narrows; widths scale with it.
    new ResizeObserver(([entry]) => {
      const width = entry.contentRect.width
      const columns = width >= 1000 ? GRID_COLUMNS : width >= 640 ? 6 : 1
      if (columns === this.columns) return
      this.columns = columns
      this.grid.style.setProperty('--cols', String(columns))
      this.place(this.preview ?? this.current())
    }).observe(this.grid)
  }

  private current(): HomeLayout { return store.state.settings.homeLayout }

  private announce(text: string): void { this.status.textContent = text }

  update(state: AppState): void {
    const visible = state.view === 'home'
    this.el.hidden = !visible
    if (visible !== this.visible) {
      this.visible = visible
      if (visible) this.enter()
      if (!visible) {
        this.setEditing(false)
        for (const card of this.cards.values()) card.view.update(state, false)
        return
      }
    }
    if (!visible) return
    if (state.settings.homeLayout !== this.layout) this.arrange(state.settings.homeLayout)
    // The store changes many times a second while agents work; widgets repaint at most a few times a second.
    const wait = PAINT_MS - (Date.now() - this.lastPaint)
    if (wait <= 0) this.paint()
    else if (!this.timer) this.timer = window.setTimeout(() => this.paint(), wait)
  }

  private paint(): void {
    window.clearTimeout(this.timer)
    this.timer = 0
    this.lastPaint = Date.now()
    const state = store.state
    if (state.view !== 'home') return
    this.title.textContent = greeting(state.now)
    this.subtitle.textContent = new Date(state.now).toLocaleDateString([], { weekday: 'long', month: 'long', day: 'numeric' })
    this.clock.textContent = new Date(state.now).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
    const counts = countSessionStates(derivePanes(state).filter(view => view.agent !== 'shell').map(view => sessionState({ status: view.status, attention: view.attention })))
    const pill = (tone: string, n: number, label: string): HTMLElement => h('span', { class: `home-pulse-pill ${tone}${n ? ' on' : ''}` }, h('span', { class: 'hw-dot', 'aria-hidden': 'true' }), h('strong', {}, String(n)), ` ${label}`)
    this.pulse.replaceChildren(pill('st-needs', counts.needs, 'need you'), pill('st-working', counts.working, 'working'), pill('st-done', counts.done, 'done'))
    for (const { id } of this.current().widgets) this.cards.get(id)?.view.update(state, true)
  }

  private setEditing(on: boolean): void {
    if (on === this.editing) return
    this.editing = on
    this.el.classList.toggle('editing', on)
    this.editBar.hidden = !on
    this.customize.setAttribute('aria-pressed', String(on))
    this.customize.classList.toggle('on', on)
    this.renderEditBar()
    // While customizing, a click or Tab lands on the layout controls, never on a widget's own buttons.
    for (const [id, card] of this.cards) { this.renderHead(id, card); card.view.body.inert = on }
    this.announce(on ? 'Customizing Home' : 'Done customizing')
  }

  private reset(): void {
    const before = this.current()
    saveLayout({ ...defaultHomeLayout(), openOnStart: before.openOnStart })
    toast('Layout reset', 'info', { label: 'Undo', run: () => saveLayout(before) })
  }

  /** Builds missing cards, drops removed ones, then places the rest; existing cards keep their state. */
  private arrange(layout: HomeLayout): void {
    this.layout = layout
    this.onStart.checked = layout.openOnStart
    this.grid.dataset.density = layout.density
    this.grid.style.setProperty('--row', `${ROW_PX[layout.density]}px`)
    this.grid.style.setProperty('--gap', `${GAP_PX[layout.density]}px`)
    const shown = new Set(layout.widgets.map(item => item.id))
    for (const [id, card] of this.cards) {
      if (shown.has(id)) continue
      card.view.update(store.state, false)
      card.el.remove()
      this.cards.delete(id)
    }
    for (const { id } of layout.widgets) if (!this.cards.has(id)) this.createCard(id)
    this.place(layout)
    this.grid.querySelector('.home-none')?.remove()
    if (layout.widgets.length === 0) this.grid.append(h('div', { class: 'home-none' }, h('p', {}, 'Home is empty.'), h('button', { type: 'button', class: 'btn primary small', onClick: () => this.setEditing(true) }, 'Add widgets')))
    for (const [id, card] of this.cards) this.renderHead(id, card)
    this.renderEditBar()
    this.lastPaint = 0
  }

  /** Puts cards in `layout`'s order and sizes, sliding them to their new places. */
  private place(layout: HomeLayout): void {
    const before = new Map([...this.cards].map(([id, card]) => [id, card.el.getBoundingClientRect()]))
    for (const [index, { id, w, h: rows }] of layout.widgets.entries()) {
      const card = this.cards.get(id)
      if (!card) continue
      card.el.style.gridColumn = `span ${spanFor(w, this.columns, id)}`
      card.el.style.gridRow = `span ${rowsFor(id, w, rows, this.columns)}`
      card.el.style.setProperty('--i', String(index))
      card.el.dataset.w = String(w)
      card.el.dataset.h = String(rows)
      card.size.textContent = `${w} × ${rows}`
      if (this.grid.children[index] !== card.el) this.grid.insertBefore(card.el, this.grid.children[index] ?? null)
    }
    if (reducedMotion()) return
    for (const [id, card] of this.cards) {
      const from = before.get(id)
      const to = card.el.getBoundingClientRect()
      if (!from || from.width === 0 || (from.left === to.left && from.top === to.top)) continue
      card.el.animate([{ transform: `translate(${from.left - to.left}px, ${from.top - to.top}px)` }, { transform: 'none' }], { duration: 220, easing: 'cubic-bezier(.23, 1, .32, 1)' })
    }
  }

  private createCard(id: WidgetId): Card {
    const view = (BOARD_WIDGET_IDS as readonly string[]).includes(id) ? BOARD_FACTORY[id as BoardWidgetId]() : WIDGET_FACTORY[id as Exclude<WidgetId, BoardWidgetId>]()
    const head = h('header', { class: 'home-card-head' })
    const size = h('span', { class: 'home-size-badge', 'aria-hidden': 'true' })
    const corner = h('span', { class: 'home-resize', title: 'Drag to resize', 'aria-hidden': 'true' })
    const el = h('section', { class: `home-card hw-card-${id}${WIDGETS[id].bare ? ' bare' : ''}`, 'data-widget': id, 'aria-label': WIDGETS[id].title }, head, view.body, size, corner)
    el.addEventListener('pointerdown', event => this.startDrag(id, el, event))
    corner.addEventListener('pointerdown', event => this.startResize(id, event))
    view.body.inert = this.editing
    const card = { el, head, size, view }
    this.cards.set(id, card)
    return card
  }

  /**
   * Customizing: press a card and move past a few pixels to lift it. A copy follows the pointer, the grid reflows live
   * as it passes other cards, release keeps the new order and Escape puts everything back.
   */
  private startDrag(id: WidgetId, el: HTMLElement, event: PointerEvent): void {
    if (!this.editing || event.button !== 0 || (event.target as HTMLElement).closest('input, select, textarea, a, .home-resize, button:not(.home-handle)')) return
    const startX = event.clientX
    const startY = event.clientY
    let ghost: HTMLElement | null = null
    const move = (moveEvent: PointerEvent): void => {
      if (!ghost) {
        if (Math.hypot(moveEvent.clientX - startX, moveEvent.clientY - startY) < 6) return
        const rect = el.getBoundingClientRect()
        ghost = el.cloneNode(true) as HTMLElement
        ghost.classList.add('home-ghost')
        ghost.removeAttribute('data-widget')
        ghost.setAttribute('aria-hidden', 'true')
        ghost.style.width = `${Math.min(rect.width, 420)}px`
        ghost.style.height = `${Math.min(rect.height, 260)}px`
        document.body.append(ghost)
        document.body.classList.add('dragging-ui')
        el.classList.add('drag-source')
      }
      ghost.style.transform = `translate(${moveEvent.clientX + 14}px, ${moveEvent.clientY + 14}px) rotate(1.5deg)`
      const target = document.elementsFromPoint(moveEvent.clientX, moveEvent.clientY).map(node => node.closest<HTMLElement>('.home-grid > .home-card')).find(Boolean)
      if (!target || target === el) return
      const base = this.preview ?? this.current()
      const to = base.widgets.findIndex(item => item.id === target.dataset.widget)
      if (to < 0) return
      this.preview = moveWidget(base, id, to)
      this.place(this.preview)
    }
    const finish = (keep: boolean): void => {
      document.removeEventListener('pointermove', move, true)
      document.removeEventListener('pointerup', up, true)
      document.removeEventListener('pointercancel', cancel, true)
      document.removeEventListener('keydown', key, true)
      if (!ghost) return
      ghost.remove()
      document.body.classList.remove('dragging-ui')
      el.classList.remove('drag-source')
      // The click that ends a drag must not land on whatever is under the pointer.
      document.addEventListener('click', swallow, { capture: true, once: true })
      window.setTimeout(() => document.removeEventListener('click', swallow, true), 0)
      const moved = this.preview
      this.preview = null
      if (keep && moved && moved !== this.current()) {
        saveLayout(moved)
        this.announce(`${WIDGETS[id].title} moved to position ${moved.widgets.findIndex(item => item.id === id) + 1}`)
      } else this.place(this.current())
    }
    const swallow = (click: Event): void => click.stopPropagation()
    const up = (): void => finish(true)
    const cancel = (): void => finish(false)
    const key = (keyEvent: KeyboardEvent): void => { if (keyEvent.key === 'Escape') { keyEvent.stopPropagation(); finish(false) } }
    document.addEventListener('pointermove', move, true)
    document.addEventListener('pointerup', up, true)
    document.addEventListener('pointercancel', cancel, true)
    document.addEventListener('keydown', key, true)
  }

  /** Dragging the corner snaps width to columns and height to rows, live; the size saves on release. */
  private startResize(id: WidgetId, event: PointerEvent): void {
    if (!this.editing || event.button !== 0) return
    event.preventDefault()
    event.stopPropagation()
    const card = this.cards.get(id)
    const start = this.current().widgets.find(item => item.id === id)
    if (!card || !start) return
    const corner = event.target as HTMLElement
    corner.setPointerCapture(event.pointerId)
    const gap = GAP_PX[this.current().density]
    const column = (this.grid.clientWidth - parseFloat(getComputedStyle(this.grid).paddingLeft) * 2 + gap) / this.columns
    const row = ROW_PX[this.current().density] + gap
    const scale = GRID_COLUMNS / this.columns
    let next = { w: start.w, h: start.h }
    card.el.classList.add('resizing')
    const move = (moveEvent: PointerEvent): void => {
      next = clampSize(id, start.w + Math.round((moveEvent.clientX - event.clientX) / column) * scale, start.h + Math.round((moveEvent.clientY - event.clientY) / row))
      this.preview = resizeWidget(this.current(), id, next.w, next.h)
      this.place(this.preview)
    }
    const up = (): void => {
      corner.removeEventListener('pointermove', move)
      corner.removeEventListener('pointerup', up)
      corner.removeEventListener('pointercancel', up)
      card.el.classList.remove('resizing')
      this.preview = null
      if (next.w !== start.w || next.h !== start.h) {
        saveLayout(resizeWidget(this.current(), id, next.w, next.h))
        this.announce(`${WIDGETS[id].title}: ${next.w} columns by ${next.h} rows`)
      } else this.place(this.current())
    }
    corner.addEventListener('pointermove', move)
    corner.addEventListener('pointerup', up)
    corner.addEventListener('pointercancel', up)
  }

  private remove(id: WidgetId): void {
    const before = this.current()
    const index = before.widgets.findIndex(item => item.id === id)
    const size = before.widgets[index]
    saveLayout(removeWidget(before, id))
    this.announce(`${WIDGETS[id].title} removed`)
    toast(`${WIDGETS[id].title} removed`, 'info', { label: 'Undo', run: () => saveLayout(addWidget(this.current(), id, index, size)) })
  }

  private renderHead(id: WidgetId, card: Card): void {
    const info = WIDGETS[id]
    const title = h('h2', { class: 'home-card-title' }, h('span', { class: 'home-card-icon', 'aria-hidden': 'true' }, icon(WIDGET_ICON[id])), info.title)
    if (!this.editing) {
      card.head.replaceChildren(title, h('span', { class: 'spacer' }), ...card.view.tools)
      return
    }
    const layout = this.current()
    const index = layout.widgets.findIndex(item => item.id === id)
    const handle = h('button', { type: 'button', class: 'icon-btn home-handle', title: 'Drag to move. Arrows move, Shift+arrows resize',
      'aria-label': `${info.title}, position ${index + 1} of ${layout.widgets.length}. Arrows move, Shift plus arrows resize.` }, icon(ICONS.grip))
    handle.addEventListener('keydown', event => this.keyboard(id, event))
    const remove = h('button', { type: 'button', class: 'icon-btn home-remove', title: `Remove ${info.title}`, 'aria-label': `Remove ${info.title}`, onClick: () => this.remove(id) }, icon(ICONS.close))
    card.head.replaceChildren(handle, title, h('span', { class: 'spacer' }), remove)
  }

  private keyboard(id: WidgetId, event: KeyboardEvent): void {
    const layout = this.current()
    const index = layout.widgets.findIndex(item => item.id === id)
    const item = layout.widgets[index]
    const dx = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0
    const dy = event.key === 'ArrowUp' ? -1 : event.key === 'ArrowDown' ? 1 : 0
    if (!item || (dx === 0 && dy === 0 && event.key !== 'Home' && event.key !== 'End')) return
    event.preventDefault()
    if (event.shiftKey && (dx || dy)) {
      const size = clampSize(id, item.w + dx, item.h + dy)
      saveLayout(resizeWidget(layout, id, size.w, size.h))
      this.announce(`${WIDGETS[id].title}: ${size.w} columns by ${size.h} rows`)
    } else {
      const to = event.key === 'Home' ? 0 : event.key === 'End' ? layout.widgets.length - 1 : index + (dx || dy)
      saveLayout(moveWidget(layout, id, to))
      this.announce(`${WIDGETS[id].title} moved to position ${Math.max(0, Math.min(layout.widgets.length - 1, to)) + 1}`)
    }
    requestAnimationFrame(() => (this.cards.get(id)?.head.querySelector('.home-handle') as HTMLElement | null)?.focus())
  }

  /** Cards rise in one after another each time Home opens; CSS skips it when motion is reduced. */
  private enter(): void {
    this.grid.classList.remove('entering')
    void this.grid.offsetWidth
    this.grid.classList.add('entering')
    window.setTimeout(() => this.grid.classList.remove('entering'), 1200)
  }

  private renderEditBar(): void {
    if (!this.editing) return
    const layout = this.current()
    const ids = layout.widgets.map(item => `${item.id}:${item.w}:${item.h}`).join()
    this.presets.replaceChildren(...HOME_PRESETS.map(preset => {
      const on = preset.widgets().map(item => `${item.id}:${item.w}:${item.h}`).join() === ids
      return h('button', { type: 'button', class: `home-preset${on ? ' on' : ''}`, 'aria-pressed': String(on), title: preset.description, onClick: () => {
        const before = this.current()
        saveLayout(applyPreset(before, preset.id))
        toast(`${preset.title} layout`, 'info', { label: 'Undo', run: () => saveLayout(before) })
      } }, h('span', { class: 'home-preset-art', 'aria-hidden': 'true' }, ...preset.widgets().slice(0, 8).map(item => h('i', { style: `grid-column: span ${item.w}; grid-row: span ${Math.max(1, Math.round(item.h / 2))}` }))), preset.title)
    }))
    this.density.replaceChildren(...(['comfortable', 'compact'] as const).map(value => h('button', {
      type: 'button', class: `home-seg-option${layout.density === value ? ' on' : ''}`, 'aria-pressed': String(layout.density === value),
      onClick: () => saveLayout({ ...this.current(), density: value })
    }, value === 'comfortable' ? 'Comfortable' : 'Compact')))
    const hidden = hiddenWidgets(layout)
    this.gallery.replaceChildren(...(hidden.length === 0
      ? [h('p', { class: 'home-editbar-hint' }, 'Every widget is on Home.')]
      : hidden.map(id => h('button', { type: 'button', class: 'home-gallery-item', role: 'listitem',
        onClick: () => { saveLayout(addWidget(this.current(), id)); this.announce(`${WIDGETS[id].title} added`); requestAnimationFrame(() => this.cards.get(id)?.el.scrollIntoView({ behavior: reducedMotion() ? 'auto' : 'smooth', block: 'nearest' })) } },
      h('span', { class: 'home-gallery-add', 'aria-hidden': 'true' }, icon(WIDGET_ICON[id])),
      h('span', { class: 'home-gallery-text' }, h('strong', {}, WIDGETS[id].title), h('span', {}, WIDGETS[id].description)),
      h('span', { class: 'home-gallery-plus', 'aria-hidden': 'true' }, icon(ICONS.plus))))))
  }
}
