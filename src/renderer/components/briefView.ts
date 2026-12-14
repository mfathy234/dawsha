import { groupPullRequests, type PrLane } from '../../shared/prBoard'
import { pipelineLabel, providerLabel, type BoardScope, type PullRequest, type ProjectDelivery, type WorkItem } from '../../shared/devops'
import { choices, countPullRequests, countWorkItems, DEFAULT_ITEM_FILTER, DEFAULT_PR_FILTER, filterPullRequests, filterWorkItems, type ItemFilter, type PrFilter, type PrShow } from '../../shared/boardFilter'
import { linkedItemLabel, linkedPullRequestText, mergePullRequestLinks } from '../../shared/boardLinks'
import { reviewerSentence } from '../../shared/reviewText'
import { groupWorkItems, STAGE_ORDER, STAGE_TITLE, workTypeLabel } from '../../shared/workBoard'
import { focusPane } from '../actions'
import { api } from '../api'
import { derivePanes } from '../derive'
import { h } from '../dom'
import { isOverlayOpen } from '../overlayOpen'
import { store, type AppState } from '../state'
import { devops, unwrap } from '../devops/client'
import { DeliveryFeed, deliveryButton, deliveryNotice } from '../devops/deliveryFeed'
import { openPullRequest } from '../devops/navigation'
import { startFromWorkItem } from '../devops/sessions'
import { loadBoardItems, paragraphs, picker, segmented, type ItemSet } from './boardParts'
import { backToSessionButton } from './backToSession'
import { avatar } from './prReviewParts'
import './briefView.css'

type Tab = 'prs' | 'items'
type PrRow = { kind: 'pr'; key: string; project: ProjectDelivery; pr: PullRequest }
type ItemRow = { kind: 'item'; key: string; project: ProjectDelivery; item: WorkItem }
type Row = PrRow | ItemRow
type Detail = WorkItem | 'loading' | Error

const LANES: readonly { lane: PrLane; title: string; empty: string }[] = [
  { lane: 'Inbox', title: 'Needs you', empty: 'Nothing needs you right now.' },
  { lane: 'Replied', title: 'Waiting on others', empty: 'Nobody owes you an answer.' },
  { lane: 'Ready', title: 'Ready to merge', empty: 'Nothing is ready to merge yet.' }
]
const SHOW: readonly (readonly [PrShow, string])[] = [['all', 'Everything'], ['review', 'Asked to review'], ['mine', 'Mine']]
const SCOPES: readonly (readonly [BoardScope, string])[] = [['sprint', 'Current sprint'], ['open', 'All open']]
const TAB_KEY = 'dawsha.board.tab'
const FILTER_KEY = 'dawsha.board.filters'

function savedFilters(): { pr: PrFilter; item: ItemFilter; scope: BoardScope } {
  try {
    const raw = JSON.parse(localStorage.getItem(FILTER_KEY) ?? '{}') as Partial<{ pr: PrFilter; item: ItemFilter; scope: BoardScope }>
    return { pr: { ...DEFAULT_PR_FILTER, ...raw.pr, query: '' }, item: { ...DEFAULT_ITEM_FILTER, ...raw.item, query: '' }, scope: raw.scope === 'open' ? 'open' : 'sprint' }
  } catch {
    return { pr: DEFAULT_PR_FILTER, item: DEFAULT_ITEM_FILTER, scope: 'sprint' }
  }
}

/** The Board: your pull requests and the team's stories and tasks, as roomy grouped lists you can search and filter. */
export class BriefViewComponent {
  readonly el = h('main', { class: 'delivery-view wb-view', 'aria-label': 'Board', hidden: true })
  private readonly feed = new DeliveryFeed(() => this.render(store.state))
  private readonly refresh = deliveryButton('Refresh', () => this.reload())
  private backPane = ''
  private readonly back = backToSessionButton('', () => { if (this.backPane) focusPane(this.backPane) }, 'wb-back')
  private readonly tabs = h('div', { class: 'rp-tabs wb-tabs', role: 'tablist', 'aria-label': 'Board' })
  private readonly search = h('input', { type: 'search', class: 'wb-search', placeholder: 'Search', 'aria-label': 'Search the board',
    onInput: () => this.setQuery(this.search.value) }) as HTMLInputElement
  private readonly controls = h('div', { class: 'wb-controls' })
  private readonly notice = h('div', { class: 'delivery-notice-slot' })
  private readonly body = h('div', { class: 'wb-body' })
  private tab: Tab = localStorage.getItem(TAB_KEY) === 'items' ? 'items' : 'prs'
  private filters = savedFilters()
  private readonly itemSets = new Map<BoardScope, ItemSet>()
  private readonly details = new Map<string, Detail>()
  private rows: Row[] = []
  private prIndex = new Map<string, PullRequest>()
  private itemIndex = new Map<string, WorkItem>()
  private selected = ''
  private expanded = ''
  private collapsed = new Set<string>()
  private focusOnLoad = false

  constructor() {
    this.el.append(h('header', { class: 'delivery-header wb-header' }, h('h1', {}, 'Board'), this.tabs, this.back, this.refresh),
      h('div', { class: 'wb-toolbar' }, this.search, this.controls), this.notice, this.body)
    this.el.addEventListener('keydown', event => this.keys(event))
  }

  update(state: AppState): void {
    const shown = this.el.hidden && state.view === 'brief'
    if (shown) this.focusOnLoad = true
    this.el.hidden = state.view !== 'brief'
    const projectKey = JSON.stringify(state.settings.projects.map(project => [project.id, project.folder]))
    this.feed.update(!this.el.hidden, state.settings.devops.refreshMinutes, projectKey, true)
    if (this.el.hidden) return
    // The store changes on every bit of session output. Rebuilding the lists each time reset hover, open menus and
    // the scroll position, so only the back button follows sessions; the lists rebuild when the Board's own inputs change.
    const inputs = `${projectKey}|${JSON.stringify(state.settings.devops)}`
    if (shown || inputs !== this.lastInputs) {
      this.lastInputs = inputs
      this.render(state)
    } else this.renderBack(state)
  }

  private lastInputs = ''

  private projects(state: AppState): ProjectDelivery[] {
    return (this.feed.snapshot?.projects ?? []).filter(project => project.provider && !state.settings.devops.hiddenProjectIds.includes(project.id))
  }

  private reload(): void {
    this.itemSets.clear()
    this.details.clear()
    void this.feed.refresh()
  }

  private save(): void {
    localStorage.setItem(FILTER_KEY, JSON.stringify(this.filters))
    this.render(store.state)
  }

  private setQuery(query: string): void {
    if (this.tab === 'prs') this.filters = { ...this.filters, pr: { ...this.filters.pr, query } }
    else this.filters = { ...this.filters, item: { ...this.filters.item, query } }
    this.render(store.state)
  }

  private render(state: AppState): void {
    if (state.view !== 'brief') return
    const projects = this.projects(state)
    const prs: PrRow[] = projects.flatMap(project => project.prs.map(pr => ({ kind: 'pr' as const, key: `pr-${project.id}-${pr.id}`, project, pr })))
    const set = this.tab === 'items' ? this.itemSet(projects) : undefined
    this.indexLinks(prs)
    this.dropVanishedProject(projects)
    this.renderTabs(prs, set)
    this.renderBack(state)
    this.refresh.disabled = this.feed.loading
    this.refresh.textContent = this.feed.loading ? 'Refreshing…' : 'Refresh'
    const loading = (this.feed.loading && !this.feed.snapshot) || !!set?.loading
    this.body.setAttribute('aria-busy', String(loading))
    this.search.placeholder = this.tab === 'prs' ? 'Search by title, number, person or branch' : 'Search by title, number or person'
    if (document.activeElement !== this.search) this.search.value = this.tab === 'prs' ? this.filters.pr.query : this.filters.item.query
    const project = this.projectControl(projects)
    this.controls.replaceChildren(...(this.tab === 'prs' ? this.prControls(prs) : this.itemControls(set)), ...(project ? [project] : []))
    const notices = [deliveryNotice(this.feed, projects), ...(set?.notices.length ? [h('div', { class: 'delivery-notice', role: 'status' }, h('p', {}, set.notices.join(' ')))] : [])]
    this.notice.replaceChildren(...notices.filter((notice): notice is HTMLElement => !!notice))
    if (loading) {
      this.rows = []
      this.body.replaceChildren(skeleton())
      return
    }
    this.body.replaceChildren(...(this.tab === 'prs' ? this.prSections(prs) : this.itemSections(this.itemRows(set?.items ?? [], prs))))
    if (!this.rows.some(row => row.key === this.selected)) this.selected = this.rows[0]?.key ?? ''
    this.markSelected()
    if (this.focusOnLoad && this.rows.length && !isOverlayOpen() && document.activeElement !== this.search) {
      this.focusOnLoad = false
      this.focusSelected()
    }
  }

  /** Offers the way back to the session you came from, like Files and HTTP do. */
  private renderBack(state: AppState): void {
    const view = derivePanes(state).find(candidate => candidate.pane.id === (state.focusedId ?? state.panes[0]?.id))
    this.backPane = view?.pane.id ?? ''
    this.back.hidden = !view
    if (!view) return
    this.back.querySelector('span[dir="auto"]')!.textContent = `Back to ${view.title}`
    this.back.title = `Back to the ${view.title} session`
  }

  private itemSet(projects: ProjectDelivery[]): ItemSet | undefined {
    const scope = this.filters.scope
    const known = this.itemSets.get(scope)
    if (known || !this.feed.snapshot) return known ?? { loading: true, items: [], notices: [] }
    const pending: ItemSet = { loading: true, items: [], notices: [] }
    this.itemSets.set(scope, pending)
    void loadBoardItems(projects, scope).then(result => {
      if (this.itemSets.get(scope) !== pending) return
      this.itemSets.set(scope, { loading: false, ...result })
      this.render(store.state)
    })
    return pending
  }

  /** Lets a row name what it links to: the pull requests on the board and every story or task read so far. */
  private indexLinks(prs: readonly PrRow[]): void {
    this.prIndex = new Map(prs.map(row => [`${row.project.id}-${row.pr.id}`, row.pr]))
    this.itemIndex = new Map([...this.itemSets.values()].flatMap(set => set.items.map(({ project, item }) => [`${project.id}-${item.id}`, item] as const)))
  }

  private itemRows(items: ItemSet['items'], prs: readonly PrRow[]): ItemRow[] {
    return items.map(({ project, item }) => ({ kind: 'item', key: `item-${project.id}-${item.id}`, project,
      item: mergePullRequestLinks(item, prs.filter(row => row.project.id === project.id).map(row => row.pr)) }))
  }

  private prFilterRows(rows: readonly PrRow[]) {
    return rows.map(row => ({ ...row.pr, boardKey: row.key, projectName: row.project.name, projectId: row.project.id }))
  }

  private renderTabs(prs: readonly PrRow[], set: ItemSet | undefined): void {
    const itemSet = set ?? this.itemSets.get(this.filters.scope)
    const prCount = countPullRequests(this.prFilterRows(prs), this.filters.pr, pr => pr.projectName, pr => pr.projectId)
    const itemCount = itemSet && !itemSet.loading
      ? countWorkItems(this.itemRows(itemSet.items, prs).map(row => ({ ...row.item, projectId: row.project.id })), this.filters.item, item => item.projectId) : undefined
    const tab = (id: Tab, label: string, count: string): HTMLElement => h('button', {
      type: 'button', role: 'tab', id: `wb-tab-${id}`, class: `rp-tab${this.tab === id ? ' selected' : ''}`, 'aria-selected': String(this.tab === id),
      onClick: () => { this.tab = id; localStorage.setItem(TAB_KEY, id); this.expanded = ''; this.search.value = ''; this.setQuery(''); this.focusOnLoad = true }
    }, label, h('span', { class: 'wb-tab-count' }, count))
    this.tabs.replaceChildren(tab('prs', 'Pull requests', this.feed.snapshot ? String(prCount) : ''), tab('items', 'Stories and tasks', itemCount === undefined ? '' : String(itemCount)))
  }

  /** A saved project that was removed or hidden would hide everything, so it falls back to every project. */
  private dropVanishedProject(projects: readonly ProjectDelivery[]): void {
    const known = (id: string): boolean => !id || projects.some(project => project.id === id)
    if (!this.feed.snapshot || (known(this.filters.pr.project) && known(this.filters.item.project))) return
    this.filters = {
      ...this.filters,
      pr: { ...this.filters.pr, project: known(this.filters.pr.project) ? this.filters.pr.project : '' },
      item: { ...this.filters.item, project: known(this.filters.item.project) ? this.filters.item.project : '' }
    }
    localStorage.setItem(FILTER_KEY, JSON.stringify(this.filters))
  }

  /** Narrows either tab to one project; only offered when more than one project is connected. */
  private projectControl(projects: readonly ProjectDelivery[]): HTMLElement | null {
    if (projects.length < 2) return null
    const value = this.tab === 'prs' ? this.filters.pr.project : this.filters.item.project
    const options = [['', 'All projects'] as const, ...[...projects].sort((a, b) => a.name.localeCompare(b.name)).map(project => [project.id, project.name] as const)]
    return picker('Project', options, [], value, project => {
      this.filters = this.tab === 'prs' ? { ...this.filters, pr: { ...this.filters.pr, project } } : { ...this.filters, item: { ...this.filters.item, project } }
      this.expanded = ''
      this.save()
    })
  }

  private prControls(rows: PrRow[]): HTMLElement[] {
    const pr = this.filters.pr
    return [
      segmented('Show', SHOW, pr.show, show => { this.filters = { ...this.filters, pr: { ...pr, show } }; this.save() }),
      picker('Author', [['', 'Any author']], choices(rows.map(row => row.pr.author)), pr.author, author => { this.filters = { ...this.filters, pr: { ...pr, author } }; this.save() })
    ]
  }

  private itemControls(set: ItemSet | undefined): HTMLElement[] {
    const item = this.filters.item
    const items = set?.items.map(row => row.item) ?? []
    return [
      segmented('Sprint', SCOPES, this.filters.scope, scope => { this.filters = { ...this.filters, scope }; this.expanded = ''; this.save() }),
      picker('Assigned to', [['me', 'Assigned to me'], ['everyone', 'Everyone'], ['unassigned', 'Nobody yet']], choices(items.map(entry => entry.assignedTo)), item.person,
        person => { this.filters = { ...this.filters, item: { ...item, person } }; this.save() }),
      picker('Type', [['', 'Every type']], choices(items.map(entry => entry.type)), item.type, type => { this.filters = { ...this.filters, item: { ...item, type } }; this.save() })
    ]
  }

  private nothing(total: number): HTMLElement[] {
    return [h('div', { class: 'wb-empty-all' },
      h('p', {}, total ? 'Nothing matches these filters.' : this.tab === 'prs' ? 'You have no open pull requests.' : 'Nothing is open here.'),
      total ? deliveryButton('Clear filters', () => this.clearFilters()) : null)]
  }

  private clearFilters(): void {
    this.search.value = ''
    this.filters = this.tab === 'prs' ? { ...this.filters, pr: DEFAULT_PR_FILTER } : { ...this.filters, item: { ...DEFAULT_ITEM_FILTER, person: 'everyone' } }
    this.save()
  }

  private prSections(all: PrRow[]): HTMLElement[] {
    const byKey = new Map(all.map(row => [row.key, row]))
    const visible = filterPullRequests(this.prFilterRows(all), this.filters.pr,
      pr => pr.projectName, pr => pr.projectId)
    const grouped = groupPullRequests(visible)
    const lanes = LANES.map(({ lane, title, empty }) => ({ id: lane, title, empty, rows: grouped[lane].map(pr => byKey.get(pr.boardKey)!) }))
    this.rows = lanes.flatMap(lane => this.collapsed.has(lane.id) ? [] : lane.rows)
    if (!visible.length) return this.nothing(all.length)
    return lanes.map(lane => this.section(lane.id, lane.title, lane.rows.length, lane.empty, lane.rows.map(row => this.prRow(row))))
  }

  private itemSections(rows: ItemRow[]): HTMLElement[] {
    const byKey = new Map(rows.map(row => [row.key, row]))
    const grouped = groupWorkItems(filterWorkItems(rows.map(row => ({ ...row.item, boardKey: row.key, projectId: row.project.id })), this.filters.item, item => item.projectId))
    const stages = STAGE_ORDER.map(stage => ({ id: stage, title: STAGE_TITLE[stage], rows: grouped[stage].map(item => byKey.get(item.boardKey)!) }))
    this.rows = stages.flatMap(stage => this.collapsed.has(stage.id) ? [] : stage.rows)
    const shown = stages.filter(stage => stage.rows.length)
    if (!shown.length) return this.nothing(rows.length)
    return shown.map(stage => this.section(stage.id, stage.title, stage.rows.length, '', stage.rows.map(row => this.itemRow(row))))
  }

  private section(id: string, title: string, count: number, empty: string, rows: HTMLElement[]): HTMLElement {
    const collapsed = this.collapsed.has(id)
    return h('section', { class: 'wb-section', 'aria-label': title },
      h('button', { type: 'button', class: 'wb-section-head', 'aria-expanded': String(!collapsed), onClick: () => {
        if (collapsed) this.collapsed.delete(id)
        else this.collapsed.add(id)
        this.render(store.state)
      } }, h('span', { class: `wb-chevron${collapsed ? ' closed' : ''}`, 'aria-hidden': 'true' }), h('h2', {}, title), h('span', { class: 'wb-count' }, String(count))),
      collapsed ? null : rows.length ? h('div', { class: 'wb-rows', role: 'list' }, ...rows) : h('p', { class: 'wb-empty' }, empty))
  }

  private prRow(row: PrRow): HTMLElement {
    const { project, pr } = row
    const unread = pr.unreadSinceMine ?? 0
    return h('button', { type: 'button', role: 'listitem', class: 'wb-row', 'data-board-key': row.key,
      'aria-label': `#${pr.id} ${pr.title}, ${project.name}`, onClick: () => { this.selected = row.key; this.openRow(row) } },
    avatar(pr.author),
    h('span', { class: 'wb-row-text' },
      h('span', { class: 'wb-row-line' },
        h('strong', { class: 'wb-title', dir: 'auto' }, pr.title),
        unread > 0 ? h('span', { class: 'wb-new' }, `${unread} new`) : null,
        h('span', { class: `wb-side delivery-${pr.pipeline}` }, pipelineLabel[pr.pipeline])),
      h('span', { class: 'wb-row-meta', dir: 'auto' },
        [`#${pr.id}`, pr.isMine ? 'You' : pr.author, project.name, providerLabel(project.provider!), pr.reviewers.length ? reviewerSentence(pr.reviewers) : '',
          (pr.workItems ?? []).map(link => linkedItemLabel(link, this.itemIndex.get(`${project.id}-${link.id}`))).join(', ')].filter(Boolean).join(' · '))))
  }

  private itemRow(row: ItemRow): HTMLElement {
    const { project, item } = row
    const open = this.expanded === row.key
    const who = item.mine ? 'You' : item.assignedTo || 'Nobody yet'
    const head = h('button', { type: 'button', class: 'wb-row', 'data-board-key': row.key, 'aria-expanded': String(open),
      'aria-label': `${workTypeLabel(item.type)} #${item.id} ${item.title}`, onClick: () => { this.selected = row.key; this.openRow(row) } },
    avatar(item.assignedTo || '?'),
    h('span', { class: 'wb-row-text' },
      h('span', { class: 'wb-row-line' },
        h('strong', { class: 'wb-title', dir: 'auto' }, item.title),
        h('span', { class: 'wb-side' }, item.state)),
      h('span', { class: 'wb-row-meta', dir: 'auto' }, [`${workTypeLabel(item.type)} #${item.id}`, who, project.name, item.iteration?.split('\\').at(-1),
        (item.pullRequests ?? []).map(link => linkedPullRequestText(link, this.prIndex.get(`${project.id}-${link.id}`))).join(', ')].filter(Boolean).join(' · '))))
    return h('div', { role: 'listitem', class: `wb-item${open ? ' open' : ''}` }, head, open ? this.itemDetail(row) : null)
  }

  private itemDetail(row: ItemRow): HTMLElement {
    const { project, item } = row
    const detail = this.details.get(row.key)
    if (!detail) {
      this.details.set(row.key, 'loading')
      void unwrap(devops().workItem(project.id, item.id)).then(
        full => { this.details.set(row.key, full) }, error => { this.details.set(row.key, error as Error) }).finally(() => this.render(store.state))
    }
    const full = detail && detail !== 'loading' && !(detail instanceof Error) ? detail : null
    const url = full?.url ?? item.url
    const linked = (item.pullRequests ?? []).flatMap(link => {
      const pr = this.prIndex.get(`${project.id}-${link.id}`)
      return [pr ? deliveryButton(`PR #${link.id} ${pr.title}`, () => openPullRequest({ projectId: project.id, id: link.id }, 'brief', pr.url)) : h('span', { class: 'wb-dim' }, `PR #${link.id}`)]
    })
    const body = detail instanceof Error ? [h('p', { class: 'wb-dim' }, `The details didn't load: ${detail.message}`)]
      : !full ? [h('span', { class: 'pr-skel-bar wide' }), h('span', { class: 'pr-skel-bar' })]
      : [
        ...(full.description ? paragraphs(full.description) : [h('p', { class: 'wb-dim' }, 'No description.')]),
        full.criteria ? h('div', { class: 'wb-criteria' }, h('h3', {}, 'Acceptance criteria'), ...paragraphs(full.criteria)) : null,
        linked.length ? h('div', { class: 'wb-linked' }, h('h3', {}, 'Pull requests'), h('div', { class: 'delivery-actions' }, ...linked)) : null
      ]
    return h('div', { class: 'wb-detail', 'aria-busy': String(!full && !(detail instanceof Error)) }, ...body,
      h('div', { class: 'delivery-actions' },
        deliveryButton('Start a session on this', () => void startFromWorkItem(project.id, item.id), true),
        url && /^https:\/\//i.test(url) ? deliveryButton('Open in browser', () => void api.openExternal(url)) : null))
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
    for (const element of this.el.querySelectorAll<HTMLElement>('[data-board-key]')) {
      const on = element.dataset.boardKey === this.selected
      element.classList.toggle('selected', on)
      element.tabIndex = on ? 0 : -1
    }
  }

  private focusSelected(): void { this.el.querySelector<HTMLElement>(`[data-board-key="${CSS.escape(this.selected)}"]`)?.focus() }

  private keys(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey || isOverlayOpen()) return
    const target = event.target as Element
    if (event.key === '/' && !target.closest('input, select, textarea')) {
      event.preventDefault()
      this.search.focus()
      return
    }
    if (event.key === 'Escape' && target === this.search && this.search.value) {
      this.search.value = ''
      this.setQuery('')
      return
    }
    if (!target.closest('[data-board-key]') || (event.key !== 'ArrowDown' && event.key !== 'ArrowUp')) return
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
    h('span', { class: 'review-avatar wb-skel-avatar' }), h('span', { class: 'wb-row-text' }, h('span', { class: 'pr-skel-bar wide' }), h('span', { class: 'pr-skel-bar' })))
  return h('div', {}, h('span', { class: 'sr-only', role: 'status' }, 'Loading your board…'),
    h('section', { class: 'wb-section', 'aria-hidden': 'true' }, h('div', { class: 'wb-section-head' }, h('span', { class: 'pr-skel-bar short' })),
      h('div', { class: 'wb-rows' }, ...Array.from({ length: 6 }, row))))
}
