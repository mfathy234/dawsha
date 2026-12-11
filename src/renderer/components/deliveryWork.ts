import { providerLabel, voteLabel, type ProjectDelivery, type PullRequest } from '../../shared/devops'
import { openSettings } from '../actions'
import { DeliveryFeed, deliveryButton, deliveryNotice, pipelineText } from '../devops/deliveryFeed'
import { openPullRequest } from '../devops/navigation'
import { unreadReviewComments } from '../devops/reviewedComments'
import { startFromWorkItem } from '../devops/sessions'
import { h } from '../dom'
import { store, type AppState } from '../state'
import './deliveryWork.css'

export class DeliveryWork {
  readonly el = h('section', { class: 'work-delivery', 'aria-label': 'Pull requests and assignments' })
  private readonly feed = new DeliveryFeed(() => this.render())
  private signature = ''

  update(state: AppState, active: boolean): void {
    this.feed.update(active, state.settings.devops.refreshMinutes, JSON.stringify(state.settings.projects.map(project => [project.id, project.folder])), false)
    if (active) this.render()
  }

  private pr(project: ProjectDelivery, pr: PullRequest): HTMLElement {
    const action = h('button', { type: 'button', class: 'work-delivery-link', onClick: () => openPullRequest({ projectId: project.id, id: pr.id }, 'work', pr.url) },
      h('strong', {}, pr.title), h('span', { class: 'delivery-source' }, `#${pr.id} / ${project.name} / ${project.provider ? providerLabel(project.provider) : ''}`))
    return h('tr', {}, h('th', { scope: 'row' }, action), h('td', {}, h('code', {}, pr.target)), h('td', {}, pipelineText(pr.pipeline)),
      h('td', {}, pr.reviewers.map(reviewer => `${reviewer.name} (${voteLabel[reviewer.vote].toLowerCase()})`).join(', ') || '—'),
      h('td', {}, String(unreadReviewComments(pr))))
  }

  private render(): void {
    const snapshot = this.feed.snapshot
    const hidden = store.state.settings.devops.hiddenProjectIds
    const key = JSON.stringify([snapshot, hidden, this.feed.loading, this.feed.error, snapshot?.projects.flatMap(project => project.prs.map(unreadReviewComments))])
    if (this.signature === key) return
    this.signature = key
    const projects = (snapshot?.projects ?? []).filter(project => !hidden.includes(project.id))
    const rows = projects.flatMap(project => project.prs.map(pr => this.pr(project, pr)))
    const items = projects.flatMap(project => project.items.map(item => h('div', { class: 'brief-context-row' },
      h('div', {}, h('strong', {}, item.title), h('div', { class: 'delivery-source' }, `#${item.id} / ${project.name}${project.provider ? ` / ${providerLabel(project.provider)}` : ''}`)),
      h('div', { class: 'delivery-meta' }, item.state, deliveryButton('Start session', () => void startFromWorkItem(project.id, item.id))))))
    this.el.replaceChildren(
      h('div', { class: 'work-delivery-heading' }, h('h2', {}, 'Your pull requests'), deliveryButton('Refresh pull requests', () => void this.feed.refresh())),
      deliveryNotice(this.feed, projects) ?? h('span', {}),
      rows.length ? h('table', { class: 'work-delivery-table' },
        h('thead', {}, h('tr', {}, ...['Pull request', 'Target', 'Pipeline', 'Reviewers', 'New comments'].map(label => h('th', { scope: 'col' }, label)))),
        h('tbody', {}, ...rows)) : h('p', { class: 'delivery-meta' }, this.feed.loading ? 'Loading pull requests…' : 'No open pull requests to show.'),
      !projects.some(project => project.provider) && !this.feed.loading ? deliveryButton('Connected accounts', () => openSettings('connected-accounts')) : h('span', {}),
      h('section', { class: 'work-delivery-items', 'aria-label': 'Assigned work items' }, h('h2', {}, 'Assigned work items'),
        items.length ? h('div', {}, ...items) : h('p', { class: 'delivery-meta' }, 'No assigned work items to show.')))
  }
}
