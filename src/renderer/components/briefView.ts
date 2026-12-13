import { groupPullRequests, type PrLane } from '../../shared/prBoard'
import { pipelineLabel, providerLabel, type PullRequest, type ProjectDelivery } from '../../shared/devops'
import { reviewerSentence } from '../../shared/reviewText'
import { h } from '../dom'
import { isOverlayOpen } from '../overlayOpen'
import { store, type AppState } from '../state'
import { DeliveryFeed, deliveryButton, deliveryNotice } from '../devops/deliveryFeed'
import { openPullRequest } from '../devops/navigation'
import './briefView.css'

const laneNames: PrLane[] = ['Inbox', 'Replied', 'Ready']
const EMPTY_LANE: Record<PrLane, string> = { Inbox: 'Nothing needs you right now.', Replied: 'Nobody owes you an answer.', Ready: 'Nothing is ready to merge yet.' }
type BoardCard = { project: ProjectDelivery; pr: PullRequest; key: string }

export class BriefViewComponent {
  readonly el = h('main', { class: 'delivery-view pr-board-view', 'aria-label': 'Reviews', hidden: true })
  private readonly lanes = new Map<PrLane, HTMLElement>()
  private readonly board = h('div', { class: 'pr-board' })
  private readonly notice = h('div', { class: 'delivery-notice-slot' })
  private readonly feed = new DeliveryFeed(() => this.render(store.state))
  private readonly refresh = deliveryButton('Refresh', () => void this.feed.refresh())
  private cards: BoardCard[] = []
  private laneCards: Record<PrLane, BoardCard[]> = { Inbox: [], Replied: [], Ready: [] }
  private selected = ''
  private focusOnLoad = false

  constructor() {
    const header = h('header', { class: 'delivery-header' }, h('h1', {}, 'Reviews'), this.refresh)
    for (const name of laneNames) {
      const lane = h('section', { class: 'pr-lane', 'aria-label': name }, h('h2', {}, name, h('span', { class: 'pr-lane-count' }, '0')), h('div', { class: 'pr-lane-cards' }))
      this.lanes.set(name, lane)
      this.board.append(lane)
    }
    this.el.append(header, this.notice, this.board)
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
    const projects = (this.feed.snapshot?.projects ?? []).filter(project => !state.settings.devops.hiddenProjectIds.includes(project.id))
    const cards = projects.flatMap(project => project.provider ? project.prs.map(pr => ({ project, pr, key: `${project.id}-${pr.id}` })) : [])
    const grouped = groupPullRequests(cards.map(card => ({ ...card.pr, __boardKey: card.key })))
    this.laneCards = { Inbox: [], Replied: [], Ready: [] }
    for (const name of laneNames) this.laneCards[name] = grouped[name].map(pr => cards.find(card => card.key === pr.__boardKey)!)
    this.cards = laneNames.flatMap(name => this.laneCards[name])
    if (!this.cards.some(card => card.key === this.selected)) this.selected = this.cards[0]?.key ?? ''
    const firstLoad = this.feed.loading && !this.feed.snapshot
    this.refresh.disabled = this.feed.loading
    this.refresh.textContent = this.feed.loading ? 'Refreshing…' : 'Refresh'
    this.board.setAttribute('aria-busy', String(this.feed.loading))
    if (firstLoad) {
      this.renderSkeleton()
      this.notice.replaceChildren()
      return
    }
    for (const name of laneNames) {
      const lane = this.lanes.get(name)!
      const rows = this.laneCards[name]
      lane.querySelector('.pr-lane-count')!.textContent = String(rows.length)
      const container = lane.querySelector('.pr-lane-cards')!
      container.replaceChildren(...(rows.length ? rows.map(card => this.card(card)) : [h('p', { class: 'pr-empty' }, EMPTY_LANE[name])]))
    }
    const notice = deliveryNotice(this.feed, projects)
    this.notice.replaceChildren(...(notice ? [notice] : []))
    if (this.focusOnLoad && this.cards.length && !isOverlayOpen()) {
      this.focusOnLoad = false
      this.focusSelected()
    }
  }

  /** First load: grey cards in the shape of the real ones, so the page does not jump when data arrives. */
  private renderSkeleton(): void {
    laneNames.forEach((name, index) => {
      const lane = this.lanes.get(name)!
      lane.querySelector('.pr-lane-count')!.textContent = ''
      lane.querySelector('.pr-lane-cards')!.replaceChildren(...Array.from({ length: 3 - index }, () =>
        h('div', { class: 'pr-card pr-skeleton', 'aria-hidden': 'true' },
          h('span', { class: 'pr-skel-bar wide' }), h('span', { class: 'pr-skel-bar' }), h('span', { class: 'pr-skel-bar short' }))))
    })
    this.lanes.get('Inbox')!.querySelector('.pr-lane-cards')!.prepend(h('span', { class: 'sr-only', role: 'status' }, 'Loading pull requests…'))
  }

  private card(card: BoardCard): HTMLElement {
    const { project, pr, key } = card
    const unread = pr.unreadSinceMine ?? 0
    const votes = pr.reviewers.length ? [reviewerSentence(pr.reviewers)] : []
    const meta = [project.name, pr.author, providerLabel(project.provider!)].filter(Boolean).join(' · ')
    return h('button', { type: 'button', class: `pr-card${key === this.selected ? ' selected' : ''}`, 'data-pr-key': key,
      'aria-label': `${providerLabel(project.provider!)} ${project.name}, #${pr.id} ${pr.title}`, tabindex: key === this.selected ? '0' : '-1',
      onClick: () => this.open(card) },
    h('span', { class: 'pr-card-head' },
      h('strong', { class: 'pr-card-title', dir: 'auto' }, `#${pr.id} ${pr.title}`),
      unread > 0 ? h('span', { class: 'pr-card-unread' }, `${unread} new`) : null),
    h('span', { class: 'pr-card-meta', dir: 'auto' }, meta),
    h('span', { class: 'pr-card-status' },
      h('span', { class: `pr-card-pipeline delivery-${pr.pipeline}` }, pipelineLabel[pr.pipeline]),
      ...(votes.length ? [h('span', { dir: 'auto' }, votes.join(' · '))] : [])))
  }

  private select(key: string): void { this.selected = key; this.render(store.state); this.focusSelected() }
  private focusSelected(): void { this.el.querySelector<HTMLElement>(`[data-pr-key="${CSS.escape(this.selected)}"]`)?.focus() }
  private open(card: BoardCard): void { openPullRequest({ projectId: card.project.id, id: card.pr.id }, 'brief', card.pr.url) }

  private keys(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey || isOverlayOpen() || !(event.target as Element).closest('.pr-card')) return
    const current = this.cards.findIndex(card => card.key === this.selected)
    if (event.key === 'Enter') {
      event.preventDefault()
      const card = this.cards[current]
      if (card) this.open(card)
    } else if (event.key.startsWith('Arrow')) {
      event.preventDefault()
      const card = this.cards[current]
      if (!card) return
      const lane = laneNames.find(name => this.laneCards[name].some(item => item.key === card.key))!
      const laneIndex = laneNames.indexOf(lane)
      const itemIndex = this.laneCards[lane].findIndex(item => item.key === card.key)
      if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
        const next = this.laneCards[lane][itemIndex + (event.key === 'ArrowDown' ? 1 : -1)]
        if (next) this.select(next.key)
      } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
        const nextLane = this.laneCards[laneNames[laneIndex + (event.key === 'ArrowRight' ? 1 : -1)]]
        if (nextLane?.length) this.select(nextLane[Math.min(itemIndex, nextLane.length - 1)].key)
      }
    }
  }
}
