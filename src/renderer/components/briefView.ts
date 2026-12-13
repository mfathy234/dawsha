import { groupPullRequests, type PrLane } from '../../shared/prBoard'
import { pipelineLabel, providerLabel, type PullRequest, type ProjectDelivery, type WorkItem } from '../../shared/devops'
import { reviewerSentence } from '../../shared/reviewText'
import { groupWorkItems, STAGE_ORDER, STAGE_TITLE, workTypeLabel } from '../../shared/workBoard'
import { api } from '../api'
import { h } from '../dom'
import { isOverlayOpen } from '../overlayOpen'
import { store, type AppState } from '../state'
import { DeliveryFeed, deliveryButton, deliveryNotice } from '../devops/deliveryFeed'
import { openPullRequest } from '../devops/navigation'
import { startFromWorkItem } from '../devops/sessions'
import './briefView.css'

type Tab = 'prs' | 'items'
type PrRow = { kind: 'pr'; key: string; project: ProjectDelivery; pr: PullRequest }
type ItemRow = { kind: 'item'; key: string; project: ProjectDelivery; item: WorkItem }
type Row = PrRow | ItemRow

const LANES: readonly { lane: PrLane; title: string; empty: string }[] = [
  { lane: 'Inbox', title: 'Needs you', empty: 'Nothing needs you right now.' },
  { lane: 'Replied', title: 'Waiting on others', empty: 'Nobody owes you an answer.' },
  { lane: 'Ready', title: 'Ready to merge', empty: 'Nothing is ready to merge yet.' }
]
const TAB_KEY = 'dawsha.board.tab'

/** The Board: your pull requests and your stories and tasks, as roomy grouped lists. */
export class BriefViewComponent {
  readonly el = h('main', { class: 'delivery-view wb-view', 'aria-label': 'Board', hidden: true })
  private readonly feed = new DeliveryFeed(() => this.render(store.state))
  private readonly refresh = deliveryButton('Refresh', () => void this.feed.refresh())
  private readonly tabs = h('div', { class: 'rp-tabs wb-tabs', role: 'tablist', 'aria-label': 'Board' })
  private readonly notice = h('div', { class: 'delivery-notice-slot' })
  private readonly body = h('div', { class: 'wb-body' })
  private tab: Tab = localStorage.getItem(TAB_KEY) === 'items' ? 'items' : 'prs'
  private rows: Row[] = []
  private selected = ''
  private expanded = ''
  private collapsedLanes = new Set<string>()
  private focusOnLoad = false

  constructor() {
    this.el.append(h('header', { class: 'delivery-header wb-header' }, h('h1', {}, 'Board'), this.tabs, this.refresh), this.notice, this.body)
    this.el.addEventListener('keydown', event => this.keys(event))
  }

  update(state: AppState): void {
    if (this.el.hidden && state.view === 'brief') this.focusOnLoad = true
    this.el.hidden = state.view !== 'brief'
    this.feed.update(!this.el.hidden, state.settings.devops.refreshMinutes,
      JSON.stringify(state.settings.projects.map(project => [project.id, project.folder])), true)
    if (!this.el.hidden) this.render(state)
  }

  private render(state: AppState): void {
    if (state.view !== 'brief') return
    const projects = (this.feed.snapshot?.projects ?? []).filter(project => project.provider && !state.settings.devops.hiddenProjectIds.includes(project.id))
    const prs: PrRow[] = projects.flatMap(project => project.prs.map(pr => ({ kind: 'pr' as const, key: `pr-${project.id}-${pr.id}`, project, pr })))
    const items: ItemRow[] = projects.flatMap(project => project.items.map(item => ({ kind: 'item' as const, key: `item-${project.id}-${item.id}`, project, item })))
    this.renderTabs(prs.length, items.length)
    this.refresh.disabled = this.feed.loading
    this.refresh.textContent = this.feed.loading ? 'Refreshing…' : 'Refresh'
    this.body.setAttribute('aria-busy', String(this.feed.loading))
    if (this.feed.loading && !this.feed.snapshot) {
      this.notice.replaceChildren()
      this.body.replaceChildren(skeleton())
      return
    }
    this.body.replaceChildren(...(this.tab === 'prs' ? this.prSections(prs) : this.itemSections(items)))
    const notice = deliveryNotice(this.feed, projects)
    this.notice.replaceChildren(...(notice ? [notice] : []))
    if (!this.rows.some(row => row.key === this.selected)) this.selected = this.rows[0]?.key ?? ''
    this.markSelected()
    if (this.focusOnLoad && this.rows.length && !isOverlayOpen()) {
      this.focusOnLoad = false
      this.focusSelected()
    }
  }

  private renderTabs(prCount: number, itemCount: number): void {
    const tab = (id: Tab, label: string, count: number): HTMLElement => h('button', {
      type: 'button', role: 'tab', id: `wb-tab-${id}`, class: `rp-tab${this.tab === id ? ' selected' : ''}`, 'aria-selected': String(this.tab === id),
      onClick: () => { this.tab = id; localStorage.setItem(TAB_KEY, id); this.expanded = ''; this.render(store.state) }
    }, label, h('span', { class: 'wb-tab-count' }, this.feed.snapshot ? String(count) : ''))
    this.tabs.replaceChildren(tab('prs', 'Pull requests', prCount), tab('items', 'Stories and tasks', itemCount))
  }

  private prSections(rows: PrRow[]): HTMLElement[] {
    const grouped = groupPullRequests(rows.map(row => ({ ...row.pr, boardKey: row.key })))
    const byKey = new Map(rows.map(row => [row.key, row]))
    const lanes = LANES.map(({ lane, title, empty }) => ({ id: lane, title, empty, rows: grouped[lane].map(pr => byKey.get(pr.boardKey)!) }))
    this.rows = lanes.flatMap(lane => this.collapsedLanes.has(lane.id) ? [] : lane.rows)
    return lanes.map(lane => this.section(lane.id, lane.title, lane.rows.length, lane.empty, lane.rows.map(row => this.prRow(row))))
  }

  private itemSections(rows: ItemRow[]): HTMLElement[] {
    const grouped = groupWorkItems(rows.map(row => ({ ...row.item, boardKey: row.key })))
    const byKey = new Map(rows.map(row => [row.key, row]))
    const stages = STAGE_ORDER.map(stage => ({ id: stage, title: STAGE_TITLE[stage], rows: grouped[stage].map(item => byKey.get(item.boardKey)!) }))
    this.rows = stages.flatMap(stage => this.collapsedLanes.has(stage.id) ? [] : stage.rows)
    if (!rows.length) return [h('p', { class: 'wb-empty-all' }, 'Nothing is assigned to you in the current sprint.')]
    return stages.filter(stage => stage.rows.length).map(stage => this.section(stage.id, stage.title, stage.rows.length, '', stage.rows.map(row => this.itemRow(row))))
  }

  private section(id: string, title: string, count: number, empty: string, rows: HTMLElement[]): HTMLElement {
    const collapsed = this.collapsedLanes.has(id)
    return h('section', { class: 'wb-section', 'aria-label': title },
      h('button', { type: 'button', class: 'wb-section-head', 'aria-expanded': String(!collapsed), onClick: () => {
        if (collapsed) this.collapsedLanes.delete(id)
        else this.collapsedLanes.add(id)
        this.render(store.state)
      } }, h('span', { class: `wb-chevron${collapsed ? ' closed' : ''}`, 'aria-hidden': 'true' }), h('h2', {}, title), h('span', { class: 'wb-count' }, String(count))),
      collapsed ? null : rows.length ? h('div', { class: 'wb-rows', role: 'list' }, ...rows) : h('p', { class: 'wb-empty' }, empty))
  }

  private prRow(row: PrRow): HTMLElement {
    const { project, pr } = row
    const unread = pr.unreadSinceMine ?? 0
    return h('button', { type: 'button', role: 'listitem', class: 'wb-row', 'data-wb-key': row.key,
      'aria-label': `#${pr.id} ${pr.title}, ${project.name}`, onClick: () => { this.selected = row.key; this.openRow(row) } },
    h('span', { class: 'wb-row-line' },
      h('span', { class: 'wb-id' }, `#${pr.id}`),
      h('strong', { class: 'wb-title', dir: 'auto' }, pr.title),
      unread > 0 ? h('span', { class: 'wb-new' }, `${unread} new`) : null,
      h('span', { class: `wb-pipeline delivery-${pr.pipeline}` }, pipelineLabel[pr.pipeline])),
    h('span', { class: 'wb-row-meta', dir: 'auto' },
      [pr.author, project.name, providerLabel(project.provider!), pr.reviewers.length ? reviewerSentence(pr.reviewers) : ''].filter(Boolean).join(' · ')))
  }

  private itemRow(row: ItemRow): HTMLElement {
    const { project, item } = row
    const open = this.expanded === row.key
    const head = h('button', { type: 'button', class: 'wb-row', 'data-wb-key': row.key, 'aria-expanded': String(open),
      'aria-label': `${workTypeLabel(item.type)} #${item.id} ${item.title}`, onClick: () => { this.selected = row.key; this.openRow(row) } },
    h('span', { class: 'wb-row-line' },
      h('span', { class: 'wb-type' }, workTypeLabel(item.type)),
      h('span', { class: 'wb-id' }, `#${item.id}`),
      h('strong', { class: 'wb-title', dir: 'auto' }, item.title),
      h('span', { class: 'wb-state' }, item.state)),
    h('span', { class: 'wb-row-meta', dir: 'auto' }, [project.name, item.iteration?.split('\\').at(-1)].filter(Boolean).join(' · ')))
    return h('div', { role: 'listitem', class: `wb-item${open ? ' open' : ''}` }, head, open ? this.itemDetail(row) : null)
  }

  private itemDetail({ project, item }: ItemRow): HTMLElement {
    const clip = (text: string): string => text.length > 900 ? `${text.slice(0, 900)}…` : text
    return h('div', { class: 'wb-detail' },
      item.description ? h('p', { dir: 'auto' }, clip(item.description)) : h('p', { class: 'wb-dim' }, 'No description.'),
      item.criteria ? h('div', {}, h('h3', {}, 'Acceptance criteria'), h('p', { dir: 'auto' }, clip(item.criteria))) : null,
      h('div', { class: 'delivery-actions' },
        deliveryButton('Start a session on this', () => void startFromWorkItem(project.id, item.id), true),
        item.url && /^https:\/\//i.test(item.url) ? deliveryButton('Open in browser', () => void api.openExternal(item.url!)) : null))
  }

  private openRow(row: Row): void {
    if (row.kind === 'pr') {
      openPullRequest({ projectId: row.project.id, id: row.pr.id }, 'brief', row.pr.url)
      return
    }
    this.expanded = this.expanded === row.key ? '' : row.key
    this.render(store.state)
    this.focusSelected()
  }

  private markSelected(): void {
    for (const element of this.el.querySelectorAll<HTMLElement>('[data-wb-key]')) {
      const on = element.dataset.boardKey === this.selected
      element.classList.toggle('selected', on)
      element.tabIndex = on ? 0 : -1
    }
  }

  private focusSelected(): void { this.el.querySelector<HTMLElement>(`[data-wb-key="${CSS.escape(this.selected)}"]`)?.focus() }

  private keys(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey || isOverlayOpen() || !(event.target as Element).closest('[data-wb-key]')) return
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    event.preventDefault()
    const index = this.rows.findIndex(row => row.key === this.selected)
    const next = this.rows[index + (event.key === 'ArrowDown' ? 1 : -1)]
    if (!next) return
    this.selected = next.key
    this.markSelected()
    this.focusSelected()
  }
}

function skeleton(): HTMLElement {
  const row = (): HTMLElement => h('div', { class: 'wb-row wb-skeleton', 'aria-hidden': 'true' },
    h('span', { class: 'pr-skel-bar wide' }), h('span', { class: 'pr-skel-bar' }))
  return h('div', {}, h('span', { class: 'sr-only', role: 'status' }, 'Loading your board…'),
    h('section', { class: 'wb-section', 'aria-hidden': 'true' }, h('div', { class: 'wb-section-head' }, h('span', { class: 'pr-skel-bar short' })),
      h('div', { class: 'wb-rows' }, ...Array.from({ length: 6 }, row))))
}
