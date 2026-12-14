import { addWidget, defaultHomeLayout, hiddenWidgets, moveWidget, removeWidget, resizeWidget, SIZE_LABEL, WIDGET_SIZES, WIDGETS, type HomeLayout, type WidgetId, type WidgetSize } from '../../shared/homeLayout'
import { saveSettings } from '../actions'
import { h, icon } from '../dom'
import { enableDrag } from '../drag'
import { ICONS } from '../icons'
import { derivePanes } from '../derive'
import { store, type AppState } from '../state'
import { countSessionStates, sessionState } from '../../shared/sessionState'
import { WIDGET_FACTORY, type HomeWidgetView } from './homeWidgets'
import './homeView.css'

const PAINT_MS = 400
const SIZE_SHORT: Record<WidgetSize, string> = { s: 'S', m: 'M', l: 'L', w: 'Full' }
const WIDGET_ICON: Record<WidgetId, string> = {
  brief: ICONS.layout, summary: ICONS.navBrief, week: ICONS.chart, focus: ICONS.timer, needs: ICONS.bell, sessions: ICONS.terminal, projects: ICONS.folder,
  todo: ICONS.circleCheck, recap: ICONS.history, prs: ICONS.prOpen, usage: ICONS.bolt, resume: ICONS.replay, scheduled: ICONS.calendar, actions: ICONS.navViews
}

interface Card {
  el: HTMLElement
  head: HTMLElement
  view: HomeWidgetView
}

function greeting(now: number): string {
  const hour = new Date(now).getHours()
  return hour < 5 ? 'Working late' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening'
}

function saveLayout(layout: HomeLayout): void {
  store.set(state => ({ ...state, settings: { ...state.settings, homeLayout: layout } }))
  void saveSettings({ homeLayout: layout })
}

/** Home: a dashboard of widgets the owner arranges: drag to reorder, pick a width, add or remove. */
export class HomeViewComponent {
  readonly el = h('main', { class: 'home-view', 'aria-label': 'Home', hidden: true })
  private readonly title = h('h1', { class: 'page-title' })
  private readonly subtitle = h('p', { class: 'page-subtitle' })
  private readonly pulse = h('div', { class: 'home-pulse', 'aria-label': 'Right now' })
  private readonly clock = h('span', { class: 'home-clock' })
  private readonly customize = h('button', { type: 'button', class: 'btn ghost', 'aria-pressed': 'false', onClick: () => this.setEditing(!this.editing) }, icon(ICONS.settings), 'Customize') as HTMLButtonElement
  private readonly onStart = h('input', { type: 'checkbox' }) as HTMLInputElement
  private readonly gallery = h('div', { class: 'home-gallery', role: 'list', 'aria-label': 'Widgets you can add' })
  private readonly editBar = h('section', { class: 'home-editbar', 'aria-label': 'Customize Home', hidden: true })
  private readonly grid = h('div', { class: 'home-grid' })
  private readonly status = h('div', { class: 'sr-only', role: 'status', 'aria-live': 'polite' })
  private readonly cards = new Map<WidgetId, Card>()
  private layout: HomeLayout | null = null
  private editing = false
  private visible = false
  private timer = 0
  private lastPaint = 0

  constructor() {
    this.onStart.addEventListener('change', () => saveLayout({ ...this.current(), openOnStart: this.onStart.checked }))
    this.editBar.append(
      h('div', { class: 'home-editbar-row' },
        h('p', { class: 'home-editbar-hint' }, 'Drag a widget to move it, or focus its handle and use the arrow keys. Pick a width on each widget.'),
        h('label', { class: 'home-check' }, this.onStart, 'Open Home when Dawsha starts'),
        h('button', { type: 'button', class: 'btn ghost small', onClick: () => { saveLayout({ ...defaultHomeLayout(), openOnStart: this.current().openOnStart }); this.announce('Layout reset') } }, 'Reset layout'),
        h('button', { type: 'button', class: 'btn primary small', onClick: () => this.setEditing(false) }, 'Done')),
      this.gallery)
    this.el.append(
      h('header', { class: 'page-header home-header' }, h('div', { class: 'page-header-copy' }, this.title, this.subtitle), this.pulse, h('div', { class: 'page-actions' }, this.clock, this.customize)),
      this.editBar, this.grid, this.status)
    this.el.addEventListener('keydown', event => { if (event.key === 'Escape' && this.editing) { event.stopPropagation(); this.setEditing(false) } })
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
    this.grid.classList.toggle('editing', on)
    this.editBar.hidden = !on
    this.customize.setAttribute('aria-pressed', String(on))
    this.customize.classList.toggle('on', on)
    this.renderGallery()
    // While customizing, a click or Tab lands on the layout controls, never on a widget's own buttons.
    for (const [id, card] of this.cards) { this.renderHead(id, card); card.view.body.inert = on }
    this.announce(on ? 'Customizing Home' : 'Done customizing')
  }

  /** Builds missing cards, drops removed ones and puts the rest in order; existing cards keep their state. */
  private arrange(layout: HomeLayout): void {
    this.layout = layout
    this.onStart.checked = layout.openOnStart
    const shown = new Set(layout.widgets.map(widget => widget.id))
    for (const [id, card] of this.cards) {
      if (shown.has(id)) continue
      card.view.update(store.state, false)
      card.el.remove()
      this.cards.delete(id)
    }
    for (const [index, { id, size }] of layout.widgets.entries()) {
      const card = this.cards.get(id) ?? this.createCard(id)
      card.el.dataset.size = size
      card.el.style.setProperty('--i', String(index))
      this.renderHead(id, card)
      this.grid.append(card.el)
    }
    if (layout.widgets.length === 0) this.grid.append(h('p', { class: 'hw-empty home-none' }, 'Home is empty. Choose Customize to add widgets.'))
    else this.grid.querySelector('.home-none')?.remove()
    this.renderGallery()
    this.lastPaint = 0
  }

  private createCard(id: WidgetId): Card {
    const view = WIDGET_FACTORY[id]()
    const head = h('header', { class: 'home-card-head' })
    const el = h('section', { class: `home-card hw-card-${id}`, 'data-widget': id, 'aria-label': WIDGETS[id].title }, head, view.body)
    enableDrag(el, {
      // Only while customizing, and never from a control inside the card.
      ignore: '.home-grid:not(.editing) .home-card, input, select, textarea, a, button:not(.home-handle)',
      targetAt: (x, y) => document.elementFromPoint(x, y)?.closest<HTMLElement>('.home-card') ?? null,
      mark: target => this.grid.querySelectorAll('.home-card').forEach(node => node.classList.toggle('drop-target', node === target && node !== el)),
      drop: target => {
        const to = this.current().widgets.findIndex(widget => widget.id === target.dataset.widget)
        if (to < 0 || target === el) return
        saveLayout(moveWidget(this.current(), id, to))
        this.announce(`${WIDGETS[id].title} moved to position ${to + 1}`)
      }
    })
    view.body.inert = this.editing
    const card = { el, head, view }
    this.cards.set(id, card)
    return card
  }

  private renderHead(id: WidgetId, card: Card): void {
    const info = WIDGETS[id]
    const title = h('h2', { class: 'home-card-title' }, h('span', { class: 'home-card-icon', 'aria-hidden': 'true' }, icon(WIDGET_ICON[id])), info.title)
    if (!this.editing) {
      card.head.replaceChildren(title, h('span', { class: 'spacer' }), ...card.view.tools)
      return
    }
    const layout = this.current()
    const index = layout.widgets.findIndex(widget => widget.id === id)
    const size = layout.widgets[index]?.size ?? info.size
    const handle = h('button', { type: 'button', class: 'icon-btn home-handle', title: 'Drag to move, or use the arrow keys', 'aria-label': `Move ${info.title}, position ${index + 1} of ${layout.widgets.length}` }, icon(ICONS.grip))
    handle.addEventListener('keydown', event => {
      const by = event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : 0
      const to = event.key === 'Home' ? 0 : event.key === 'End' ? layout.widgets.length - 1 : index + by
      if (to === index || (by === 0 && event.key !== 'Home' && event.key !== 'End')) return
      event.preventDefault()
      saveLayout(moveWidget(this.current(), id, to))
      this.announce(`${info.title} moved to position ${Math.max(0, Math.min(layout.widgets.length - 1, to)) + 1}`)
      requestAnimationFrame(() => (this.cards.get(id)?.head.querySelector('.home-handle') as HTMLElement | null)?.focus())
    })
    const sizes = h('div', { class: 'home-sizes', role: 'group', 'aria-label': `${info.title} width` }, ...WIDGET_SIZES.map(option => h('button', {
      type: 'button', class: `home-size${option === size ? ' on' : ''}`, 'aria-pressed': String(option === size), title: SIZE_LABEL[option], 'aria-label': SIZE_LABEL[option],
      onClick: () => { saveLayout(resizeWidget(this.current(), id, option)); this.announce(`${info.title}: ${SIZE_LABEL[option]}`) }
    }, SIZE_SHORT[option])))
    const remove = h('button', { type: 'button', class: 'icon-btn home-remove', title: `Remove ${info.title}`, 'aria-label': `Remove ${info.title}`,
      onClick: () => { saveLayout(removeWidget(this.current(), id)); this.announce(`${info.title} removed`) } }, icon(ICONS.close))
    card.head.replaceChildren(handle, title, h('span', { class: 'spacer' }), sizes, remove)
  }

  /** Cards rise in one after another each time Home opens; CSS skips it when motion is reduced. */
  private enter(): void {
    this.grid.classList.remove('entering')
    void this.grid.offsetWidth
    this.grid.classList.add('entering')
    window.setTimeout(() => this.grid.classList.remove('entering'), 1200)
  }

  private renderGallery(): void {
    const hidden = hiddenWidgets(this.current())
    this.gallery.replaceChildren(...(hidden.length === 0
      ? [h('p', { class: 'home-editbar-hint' }, 'Every widget is on Home. Remove one to make room, or resize them.')]
      : hidden.map(id => h('button', { type: 'button', class: 'home-gallery-item', role: 'listitem',
        onClick: () => { saveLayout(addWidget(this.current(), id)); this.announce(`${WIDGETS[id].title} added`) } },
      h('span', { class: 'home-gallery-add', 'aria-hidden': 'true' }, icon(WIDGET_ICON[id])),
      h('span', { class: 'home-gallery-text' }, h('strong', {}, WIDGETS[id].title), h('span', {}, WIDGETS[id].description))))))
  }
}
