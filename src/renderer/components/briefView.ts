import { AGENT_NAMES } from '../../shared/agents'
import { pullRequestRank } from '../../shared/briefQueue'
import { providerLabel, voteLabel, type ProjectDelivery, type PullRequest, type WorkItem } from '../../shared/devops'
import { moveSelection } from '../../shared/inbox'
import { detectPermissionPrompt, parsePermissionDetail } from '../../shared/permissionPrompt'
import { focusPane, openSettings, permissionTail, showView } from '../actions'
import { derivePanes, primaryTab } from '../derive'
import { h, icon } from '../dom'
import { answerInbox, inboxItems } from '../inbox'
import { ICONS } from '../icons'
import { isOverlayOpen } from '../overlayOpen'
import { store, type AppState } from '../state'
import { DeliveryFeed, deliveryButton, deliveryNotice, pipelineText } from '../devops/deliveryFeed'
import { openPullRequest } from '../devops/navigation'
import { startFromWorkItem } from '../devops/sessions'
import { confirmDialog } from './dialogs'
import { toast } from './toast'
import './briefView.css'

interface QueueItem {
  key: string
  rank: number
  title: string
  status: HTMLElement
  source: string
  meta: string
  detail: string
  command?: string
  open(): void
  approve?: () => void
  pr?: PullRequest
  workItem?: WorkItem
}

export class BriefViewComponent {
  readonly el = h('main', { class: 'brief-view delivery-view', 'aria-label': 'Morning brief', hidden: true })
  private readonly count = h('h2', { class: 'brief-count' })
  private readonly queue = h('div', { class: 'brief-queue', role: 'listbox', 'aria-label': 'Triage queue' })
  private readonly inspector = h('div', { class: 'brief-inspector' })
  private readonly context = h('div', { class: 'brief-context' })
  private readonly focusKeys = h('div', { class: 'delivery-keys' }, h('span', {}, h('kbd', {}, '↑ ↓'), 'Move'), h('span', {}, h('kbd', {}, 'Enter'), 'Open'))
  private readonly feed = new DeliveryFeed(() => this.render(store.state))
  private selected: string | null = null
  private items: QueueItem[] = []
  private queueKey = ''
  private detailKey = ''
  private contextKey = ''
  private focusOnLoad = false

  constructor() {
    const header = h('header', { class: 'delivery-header' }, h('h1', {}, 'Morning brief'), deliveryButton('Refresh', () => void this.feed.refresh()))
    this.el.append(header, h('div', { class: 'brief-layout' },
      h('section', { class: 'brief-side' }, this.count, this.queue, this.focusKeys),
      h('div', { class: 'brief-main' }, this.inspector, this.context)))
    this.el.addEventListener('keydown', event => this.keys(event))
  }

  update(state: AppState): void {
    if (this.el.hidden && state.view === 'brief') this.focusOnLoad = true
    this.el.hidden = state.view !== 'brief'
    this.feed.update(!this.el.hidden, state.settings.devops.refreshMinutes,
      JSON.stringify(state.settings.projects.map(project => [project.id, project.folder])), true)
    if (!this.el.hidden) this.render(state)
  }

  private projects(state: AppState): ProjectDelivery[] {
    return (this.feed.snapshot?.projects ?? []).filter(project => !state.settings.devops.hiddenProjectIds.includes(project.id))
  }

  private sessionItems(state: AppState, projects: ProjectDelivery[]): QueueItem[] {
    const hidden = state.settings.devops.hiddenProjectIds
    const projectMap = new Map(projects.map(project => [project.id, project]))
    const sourceFor = (projectId: string): string => {
      const kind = projectMap.get(projectId)?.provider
      return kind ? providerLabel(kind) : ''
    }
    const open = (paneId: string): void => { showView('grid'); focusPane(paneId) }
    const items = inboxItems(state).flatMap((item): QueueItem[] => {
      const { view, paneId } = item
      if (hidden.includes(view.pane.projectId)) return []
      const blocked = item.state === 'needs'
      const tail = blocked ? permissionTail(paneId) : ''
      const permission = blocked && detectPermissionPrompt(tail, view.agent) ? parsePermissionDetail(tail) : null
      const option = permission?.options.find(option => option.kind === 'once')
      const files = view.info.changes?.files
      return [{
        key: `session-${paneId}`, rank: blocked ? 1 : 5, title: view.title,
        status: h('span', { class: `delivery-status ${blocked ? 'delivery-attention' : ''}` }, blocked ? permission ? 'Permission needed' : 'Question waiting'
          : files == null ? 'Finished since you left' : `Finished · ${files} ${files === 1 ? 'file' : 'files'} changed`),
        source: sourceFor(view.pane.projectId), meta: [view.agent === 'shell' ? 'Shell' : AGENT_NAMES[view.agent], view.project?.name].filter(Boolean).join(' / '),
        detail: item.question || item.line, command: permission?.target,
        open: () => open(paneId),
        approve: permission?.target && option ? () => void this.approve(paneId, view.title, permission.target, option.number) : undefined
      }]
    })
    for (const view of derivePanes(state)) {
      const tab = primaryTab(view.pane)
      if (view.snoozed || hidden.includes(view.pane.projectId) || view.agent === 'shell' || tab.status !== 'exited' || tab.exitCode === 0) continue
      items.push({
        key: `crash-${view.pane.id}`, rank: 2, title: view.title, status: pipelineText('failed', 'Session failed'),
        source: sourceFor(view.pane.projectId), meta: view.project?.name ?? '',
        detail: tab.exitCode === undefined ? 'The agent could not start. Open the session for details.'
          : `The agent exited with code ${tab.exitCode}. Open the session to see its output.`,
        open: () => open(view.pane.id)
      })
    }
    return items
  }

  private async approve(paneId: string, title: string, target: string, number: number): Promise<void> {
    const confirmed = await confirmDialog({ title: `Approve the request in ${title}?`, body: target, confirmLabel: 'Approve', danger: false })
    if (!confirmed) return
    const tail = permissionTail(paneId)
    const permission = parsePermissionDetail(tail)
    if (!detectPermissionPrompt(tail) || permission.target !== target || !permission.options.some(option => option.number === number && option.kind === 'once')
      || !answerInbox(paneId, number)) {
      toast('The request changed. Open the session to review it.')
    }
  }

  private deliveryItems(projects: ProjectDelivery[]): QueueItem[] {
    return projects.flatMap(project => {
      if (!project.provider) return []
      const source = providerLabel(project.provider)
      const prs = project.prs.flatMap((pr): QueueItem[] => {
        const rank = pullRequestRank(pr)
        if (rank === null) return []
        const label = rank === 4 ? 'Review requested' : pr.pipeline === 'failed' ? 'Pipeline failed' : 'Changes requested'
        return [{ key: `pr-${project.id}-${pr.id}`, rank, title: pr.title, status: pipelineText(rank === 3 ? 'failed' : 'unknown', label),
          source, meta: `PR #${pr.id} / ${project.name}`, detail: pr.description, pr,
          open: () => openPullRequest({ projectId: project.id, id: pr.id }, 'brief', pr.url) }]
      })
      const sprint = project.items.map((item): QueueItem => ({
        key: `item-${project.id}-${item.id}`, rank: 6, title: item.title, status: pipelineText('unknown', item.iteration || item.state),
        source, meta: `#${item.id} / ${project.name}`, detail: item.description, workItem: item,
        open: () => void startFromWorkItem(project.id, item.id)
      }))
      return [...prs, ...sprint]
    })
  }

  private render(state: AppState): void {
    if (state.view !== 'brief') return
    const projects = this.projects(state)
    this.items = [...this.sessionItems(state, projects), ...this.deliveryItems(projects)].sort((first, second) => first.rank - second.rank)
    if (!this.items.some(item => item.key === this.selected)) this.selected = this.items[0]?.key ?? null
    this.renderQueue()
    if (this.focusOnLoad && this.items.length && !isOverlayOpen()) {
      this.focusOnLoad = false
      this.focusSelected()
    }
    this.renderInspector()
    const contextKey = JSON.stringify([projects, this.feed.loading, this.feed.error, this.feed.snapshot?.accounts])
    if (this.contextKey !== contextKey) {
      this.contextKey = contextKey
      this.renderContext(projects)
    }
  }

  private renderQueue(): void {
    const count = this.items.length
    this.count.textContent = `${count} ${count === 1 ? 'thing needs' : 'things need'} you`
    this.focusKeys.hidden = !count
    const key = JSON.stringify([this.selected, this.items.map(item => [item.key, item.title, item.status.textContent, item.source])])
    if (this.queueKey === key) return
    this.queueKey = key
    const hadFocus = this.queue.contains(document.activeElement)
    this.queue.replaceChildren(...this.items.map(item => h('button', {
      type: 'button', role: 'option', class: 'inbox-row brief-row', 'aria-selected': String(item.key === this.selected),
      tabindex: item.key === this.selected ? '0' : '-1',
      onClick: () => this.select(item.key)
    },
    icon(item.pr ? ICONS.navWork : item.workItem ? ICONS.navBrief : ICONS.terminal),
    h('div', {}, h('strong', {}, item.title), item.status, item.source ? h('span', { class: 'delivery-source' }, item.source) : null))))
    if (hadFocus) this.focusSelected()
  }

  private renderInspector(): void {
    const item = this.items.find(row => row.key === this.selected)
    const key = JSON.stringify([item?.key, item?.title, item?.detail, item?.command, item?.source, item?.approve !== undefined, item?.pr, this.feed.loading])
    if (this.detailKey === key) return
    this.detailKey = key
    if (!item) {
      this.inspector.replaceChildren(h('h2', {}, this.feed.loading ? 'Checking what needs you' : 'You’re caught up'),
        h('p', {}, this.feed.loading ? 'Session activity is checked alongside connected projects.' : 'No sessions, pull requests or sprint items need your attention.'),
        deliveryButton('Connected accounts', () => openSettings('connected-accounts')))
      return
    }
    const pr = item.pr
    this.inspector.replaceChildren(
      h('div', { class: 'delivery-meta' }, item.meta, item.source ? h('span', { class: 'delivery-source' }, item.source) : null),
      h('h2', {}, item.title),
      item.detail && item.detail !== item.command ? h('p', { class: 'brief-description' }, item.detail) : h('span', {}),
      item.command ? h('pre', {}, item.command) : h('span', {}),
      pr ? h('p', { class: 'delivery-meta' }, h('code', {}, pr.target), pipelineText(pr.pipeline), pr.reviewers.map(reviewer => `${reviewer.name} / ${voteLabel[reviewer.vote]}`).join(' · ')) : h('span', {}),
      h('div', { class: 'delivery-actions' }, item.approve ? deliveryButton('Approve', item.approve, true) : null,
        deliveryButton(pr ? 'Open review' : item.workItem ? 'Start session' : 'Open', item.open)))
  }

  private renderContext(projects: ProjectDelivery[]): void {
    const items = projects.flatMap(project => project.items.map(item => ({ project, item })))
    const environments = projects.flatMap(project => project.environments.map(environment => ({ project, environment })))
    this.context.replaceChildren(
      deliveryNotice(this.feed, projects) ?? h('span', {}),
      h('section', { 'aria-label': 'Assigned work items' }, h('h3', {}, 'Sprint and assigned items'),
        items.length ? h('div', {}, ...items.map(({ project, item }) => h('div', { class: 'brief-context-row' },
          h('span', {}, item.title, h('span', { class: 'delivery-source' }, project.provider ? providerLabel(project.provider) : '')),
          h('div', { class: 'delivery-meta' }, item.state, deliveryButton('Start session', () => void startFromWorkItem(project.id, item.id))))))
          : h('p', { class: 'delivery-meta' }, 'No assigned work items to show.')),
      h('section', { 'aria-label': 'Environment comparison' }, h('h3', {}, 'Environments'),
        environments.length ? h('div', {}, ...environments.map(({ project, environment }) => {
          const included = project.prs.filter(pr => pr.branch === environment.branch).map(pr => `#${pr.id}`)
          return h('div', { class: 'brief-context-row' }, h('span', {}, environment.environment, h('span', { class: 'delivery-source' }, project.provider ? providerLabel(project.provider) : '')),
            h('span', { class: 'delivery-meta' }, environment.branch ? h('code', {}, environment.branch) : 'Deployed branch unavailable',
              included.length ? `Includes ${included.join(', ')}` : environment.status))
        })) : h('p', { class: 'delivery-meta' }, 'No deployment records to show.')))
  }

  private select(key: string): void {
    this.selected = key
    this.renderQueue()
    this.renderInspector()
    this.focusSelected()
  }

  private focusSelected(): void {
    this.queue.querySelector<HTMLElement>('[aria-selected="true"]')?.focus()
  }

  private keys(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey || isOverlayOpen() || !this.queue.contains(event.target as Node)) return
    if (event.key === 'Enter') {
      event.preventDefault()
      this.items.find(item => item.key === this.selected)?.open()
    } else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
      event.preventDefault()
      const next = moveSelection(this.items.map(item => item.key), this.selected, event.key === 'ArrowUp' ? -1 : 1)
      if (next) this.select(next)
    }
  }
}
