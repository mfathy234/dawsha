import { layoutSlug, paneAgent, paneCountText } from '../../shared/layouts'
import type { SavedLayout } from '../../shared/types'
import { setFocusMovesSelected, toggleLayouts } from '../actions'
import { deleteLayout, openLayoutFromUi, renameLayout, saveCurrentLayout } from '../layoutActions'
import { h, icon, leave } from '../dom'
import { ICONS } from '../icons'
import { projectById, type AppState } from '../state'
import { setGridStyle } from '../sessionsLayout'
import { GRID_STYLE_LABELS, type GridStyle } from '../../shared/gridStyle'
import { agentMark } from './agentMark'
import { popupDismissButton } from './popupDismiss'

const POPOVER_WIDTH = 460

export class LayoutsPopoverComponent {
  private root: HTMLElement | null = null
  private signature = ''

  constructor(private readonly anchor: () => HTMLElement) {}

  update(state: AppState): void {
    if (state.layoutsOpen && !this.root) this.open()
    if (!state.layoutsOpen && this.root) this.close()
    if (this.root) this.render(state)
  }

  private open(): void {
    const rect = this.anchor().getBoundingClientRect()
    // Start-aligned with the trigger when it fits; otherwise end-aligned with it, so it never floats between the two.
    const fitsFromStart = rect.left + POPOVER_WIDTH <= window.innerWidth - 8
    const left = Math.max(8, fitsFromStart ? rect.left : rect.right - POPOVER_WIDTH)
    this.root = h('div', {
      class: 'popover layouts-popover',
      role: 'dialog',
      'aria-label': 'Saved layouts',
      style: `left:${Math.round(left)}px;top:${Math.round(rect.bottom + 6)}px`
    })
    document.body.appendChild(this.root)
    document.addEventListener('pointerdown', this.outside, true)
    document.addEventListener('keydown', this.onEscape, true)
    this.signature = ''
  }

  private readonly outside = (event: Event): void => {
    const target = event.target as Node
    if (this.root && !this.root.contains(target) && !this.anchor().contains(target)) toggleLayouts(false)
  }

  private readonly onEscape = (event: KeyboardEvent): void => {
    if (event.key !== 'Escape' || document.querySelector('.overlay:not(.leaving)')) return
    event.stopPropagation()
    toggleLayouts(false)
    this.anchor().focus()
  }

  private close(): void {
    document.removeEventListener('pointerdown', this.outside, true)
    document.removeEventListener('keydown', this.onEscape, true)
    leave(this.root)
    this.root = null
  }

  private render(state: AppState): void {
    if (!this.root) return
    const { layouts } = state.settings
    const signature = JSON.stringify([layouts, state.settings.projects.map((p) => [p.id, p.name]), state.panes.length, state.settings.gridStyle, state.settings.focusMovesSelected])
    if (signature === this.signature) return
    this.signature = signature
    const hadFocus = this.root.contains(document.activeElement)
    this.root.replaceChildren(...this.content(state, layouts))
    if (!hadFocus) this.root.querySelector<HTMLElement>('.btn')?.focus()
  }

  private content(state: AppState, layouts: SavedLayout[]): HTMLElement[] {
    const example = layouts[0] ? layoutSlug(layouts[0].name) : 'morning'
    const head = h(
      'div',
      { class: 'layouts-head' },
      h('h2', { class: 'popover-title' }, 'Layouts'),
      h('span', { class: 'muted' }, `${layouts.length} saved`),
      popupDismissButton(() => {
        toggleLayouts(false)
        this.anchor().focus()
      })
    )
    const list = h(
      'div',
      { class: 'layouts-list' },
      ...(layouts.length === 0
        ? [h('p', { class: 'popover-empty' }, 'No layouts yet. Arrange your panes, then save them to bring the same setup back later.')]
        : layouts.map((layout) => this.row(state, layout)))
    )
    const save = h(
      'button',
      {
        class: 'btn small primary',
        type: 'button',
        id: 'save-layout',
        disabled: state.panes.length === 0,
        onClick: () => {
          toggleLayouts(false)
          void saveCurrentLayout()
        }
      },
      'Save current layout…'
    )
    const foot = h(
      'div',
      { class: 'layouts-foot' },
      save,
      h('span', { class: 'muted' }, 'From a terminal: ', h('code', {}, `dawsha open ${example}`))
    )
    const savedLabel = h('span', { class: 'layouts-section-label' }, 'Saved layouts')
    return [head, this.gridStyleRow(state.settings.gridStyle, state.settings.focusMovesSelected), h('div', { class: 'layouts-divider' }), savedLabel, list, foot]
  }

  private gridStyleRow(current: GridStyle, moves: boolean): HTMLElement {
    const hints: Record<GridStyle, string> = { focus: 'One large session, the rest beside it', tiles: 'Every session the same size' }
    // A tiny drawing of the layout: three cells, the first one large in Calm focus.
    const sketch = (style: GridStyle): HTMLElement =>
      h('span', { class: `layouts-sketch ${style}`, 'aria-hidden': 'true' }, h('i'), h('i'), h('i'))
    const option = (style: GridStyle): HTMLElement =>
      h(
        'button',
        {
          class: 'layouts-grid-option',
          type: 'button',
          'aria-label': GRID_STYLE_LABELS[style],
          'aria-pressed': String(current === style),
          onClick: () => setGridStyle(style)
        },
        sketch(style),
        h('span', { class: 'layouts-grid-text' }, h('strong', {}, GRID_STYLE_LABELS[style]), h('span', {}, hints[style])),
        h('span', { class: 'layouts-check', 'aria-hidden': 'true' }, icon(ICONS.check))
      )
    return h(
      'div',
      { class: 'layouts-grid-style' },
      h('span', { class: 'layouts-section-label' }, 'Sessions grid'),
      h('div', { class: 'layouts-segment', role: 'group', 'aria-label': 'Sessions grid' }, option('focus'), option('tiles')),
      current === 'focus' ? this.moveSwitch(moves) : null
    )
  }

  private moveSwitch(moves: boolean): HTMLElement {
    const label = h('span', { class: 'layouts-switch-label' }, 'Move the session I pick to the large spot')
    const hint = h('span', { class: 'layouts-switch-hint' }, moves ? 'On: the session you select becomes the large one.' : 'Off: the large session stays put. Selecting a side session just focuses it there.')
    return h(
      'div',
      { class: 'layouts-switch-row' },
      h('span', { class: 'layouts-switch-text' }, label, hint),
      h('button', {
        class: 'toggle', type: 'button', id: 'focus-moves-selected', role: 'switch', 'aria-label': 'Move the session I pick to the large spot',
        'aria-checked': String(moves), onClick: () => setFocusMovesSelected(!moves)
      })
    )
  }

  private row(state: AppState, layout: SavedLayout): HTMLElement {
    const slots = layout.panes.map((pane) => {
      const project = projectById(state, pane.projectId)
      return h(
        'span',
        { class: `layout-slot${project ? '' : ' missing'}` },
        agentMark(paneAgent(pane)),
        project?.name ?? 'removed project'
      )
    })
    const action = (label: string, run: () => void): HTMLElement =>
      h(
        'button',
        { class: 'btn small ghost', type: 'button', 'aria-label': `${label} layout ${layout.name}`, onClick: run },
        label
      )
    return h(
      'div',
      { class: 'layout-row', 'data-layout': layout.name },
      h(
        'div',
        { class: 'layout-main' },
        h('div', { class: 'layout-title' }, h('strong', {}, layout.name), h('span', { class: 'muted' }, paneCountText(layout.panes.length))),
        h('div', { class: 'layout-slots' }, ...slots)
      ),
      h(
        'div',
        { class: 'layout-actions' },
        action('Open', () => void openLayoutFromUi(layout)),
        action('Rename', () => {
          toggleLayouts(false)
          void renameLayout(layout.id)
        }),
        action('Delete', () => {
          toggleLayouts(false)
          void deleteLayout(layout.id)
        })
      )
    )
  }
}
