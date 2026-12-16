import { agentLimits, type AgentLimitStore } from '../../shared/agentLimits'
import { workerPreset } from '../../shared/missionWorkers'
import type { MissionAction, MissionView, Worker } from '../../shared/missions'
import { api } from '../api'
import { h } from '../dom'
import { missionWizard } from '../missionWizard'
import { store } from '../state'
import { agentMark } from './agentMark'
import { confirmDialog } from './dialogs'
import { toast } from './toast'
import './missions.css'

const button = (label: string, click: () => void, cls = '') =>
  h('button', { type: 'button', class: cls, onClick: click }, label)
const note = (text: string) => h('p', { class: 'mission-help' }, text)
const status = (text: string) => h('span', { class: 'mission-status', 'data-state': text }, text)
const tabs = ['Tasks', 'Review', 'Activity', 'Shared state'] as const
function workerName(worker: Worker) {
  const name = workerPreset(worker.id)?.name
  return (name || worker.id) + ' · ' + (worker.model || worker.provider)
}

export class MissionsView {
  private readonly body = h('div', { class: 'mission-content' })
  private readonly access = h('input', { type: 'checkbox', id: 'mission-agent-access', 'aria-describedby': 'mission-agent-access-help', onChange: () => void this.setAccess(this.access.checked) })
  readonly el = h('section', { class: 'missions', hidden: true, 'aria-label': 'Missions' },
    h('div', { class: 'mission-access' },
      h('label', { class: 'mission-check', for: 'mission-agent-access' }, this.access, h('span', {}, 'Agent access to Missions')),
      h('p', { class: 'mission-help', id: 'mission-agent-access-help' },
        'Regular Claude and Codex chats in the same project can see mission status and create unapproved drafts. They cannot approve, start, run or edit plans. ' +
        'After turning this on, open a new pane. Turning it off revokes access immediately.')),
    this.body)
  private missions: MissionView[] = []
  private id = ''
  private index = 0
  private tab: typeof tabs[number] = 'Tasks'
  private wizard = false
  private busy = false
  private next = 0
  private limits: AgentLimitStore = {}
  private signature = ''

  show(visible: boolean) {
    this.el.hidden = !visible
    if (visible) {
      this.access.checked = store.state.settings.missionAgentAccess === true
      this.next = 0
      this.refresh()
    }
  }

  private async setAccess(missionAgentAccess: boolean) {
    this.access.disabled = true
    try {
      await api.updateSettings({ missionAgentAccess })
      store.set(s => ({ ...s, settings: { ...s.settings, missionAgentAccess } }))
    } catch (error) {
      toast('Could not save agent access. ' + String(error))
    } finally {
      // Shows what was saved, so a failed revocation never looks revoked.
      this.access.checked = store.state.settings.missionAgentAccess === true
      this.access.disabled = false
    }
  }

  refresh() {
    if (!this.busy && !this.wizard && Date.now() >= this.next) void this.load()
  }

  private async load() {
    this.busy = true
    this.next = Date.now() + 4000
    try {
      const [missions, known] = await Promise.all([api.missions.list(), api.knownLimits().catch(() => null)])
      if (this.wizard) return
      this.limits = { claude: known?.claude ?? undefined, codex: known?.codex ?? undefined }
      const signature = JSON.stringify([missions.map(m => [m.id, m.revision, m.waiting]), this.limits])
      if (this.signature === signature) return
      this.signature = signature
      this.missions = missions
      if (!missions.length) return this.edit()
      if (!missions.some(m => m.id === this.id)) this.id = missions[0].id
      this.render()
    } catch (error) {
      if (this.wizard) return
      this.next = Infinity
      this.signature = ''
      this.body.replaceChildren(note(String(error)), button('Try again', () => void this.load()))
    } finally { this.busy = false }
  }

  private edit(existing?: MissionView) {
    this.wizard = true
    this.body.scrollTop = 0
    missionWizard(this.body,store.state.settings, id => {
      this.wizard = false
      this.signature = ''
      this.select(id)
      void this.load()
    }, () => {
      this.wizard = false
      if (this.missions.length) this.render()
      else this.body.replaceChildren(button('New mission',() => this.edit(), 'mission-primary'))
    }, existing)
  }

  private select(id: string) {
    this.id = id
    this.index = 0
    this.tab = 'Tasks'
  }

  private async command(m: MissionView, action: MissionAction, worker?: Worker) {
    const task = m.plan.tasks[this.index]
    const prompts = {
      pause: 'Pause new assignments? Active workers will finish their current assignment.',
      approve: 'Start the approved workers? They can send task details, constraints and the contents of owned files to ' +
        m.plan.workers.map(workerName).join(', ') + '. Changes stay on local task branches. Acceptance criteria are reviewed, not executed as commands.',
      resume: 'Allow the next eligible work or review to start using your saved settings?',
      handoff: 'Send the task and its available checkpoint to ' + (worker && workerName(worker)) + ' on its next run?',
      recover: 'Only recover if you have confirmed the previous worker has stopped. Unfinished changes may need review.',
      cancel: 'Stop the active worker and pause the mission? Unsaved output may be lost.',
      retry: 'Queue another attempt using the approved file list and workers?'
    }
    const name = task ? task.title.trim().split('\n')[0] || task.id : m.plan.title
    const labels = {
      pause: `Pause ${m.plan.title}`, approve: `Start ${m.plan.title}`, resume: `Resume ${m.plan.title}`,
      handoff: `Hand off ${name}`, recover: `Recover ${name}`, cancel: `Stop worker on ${name}`, retry: `Retry ${name}`
    }
    const onTask = action === 'handoff' || action === 'recover' || action === 'cancel' || action === 'retry'
    if (!await confirmDialog({ title: onTask ? `${name} · ${m.plan.title}` : m.plan.title, body: prompts[action], confirmLabel: labels[action], danger: action === 'cancel' })) return
    try {
      await api.missions.command(m.id, m.revision, action, task.id, worker?.id)
    } catch (error) { toast(String(error)) }
    await this.load()
  }

  private sidebar(m: MissionView) {
    const side = h('aside', { class: 'mission-side' }, button('New mission', () => this.edit(), 'mission-primary'),
      ...this.missions.map(item => button(item.plan.title, () => {
        this.select(item.id)
        this.render()
      }, item === m ? 'selected' : '')))
    const capacity = h('section', {}, h('h3', {}, 'Model capacity'))
    for (const provider of new Set(m.plan.workers.map(w => w.provider))) {
      const limit = agentLimits(this.limits, provider, Date.now())
      const left = limit.state === 'fresh' && limit.windows.length ? Math.max(0, 100 - Math.max(...limit.windows.map(w => w.percent))) : null
      capacity.append(h('div', { class: 'mission-row' }, agentMark(provider), provider, h('small', {}, left === null ? 'No fresh reading' : Math.floor(left) + '% left')))
      if (left !== null) capacity.append(h('progress', { max: 100, value: left, 'aria-label': provider + ' remaining quota' }))
    }
    capacity.append(note(m.plan.reserve + '% reserved · ' + (m.plan.allowSwitch ? 'Automatic routing' : 'Manual handoffs')))
    side.append(capacity)
    return side
  }

  private render() {
    const m = this.missions.find(item => item.id === this.id)
    if (!m) return
    if (this.index >= m.tasks.length) this.index = 0
    const done = m.tasks.filter(t => t.state === 'done').length
    const head = h('div', { class: 'mission-row' }, h('h2', {}, m.plan.title), status(m.status))
    if (m.status !== 'running' && !m.tasks.some(t => t.active)) head.append(button('Edit plan', () => this.edit(m)))
    if (m.status !== 'complete') {
      const action = m.status === 'draft' ? 'approve' : m.status === 'running' ? 'pause' : 'resume'
      head.append(button({ approve: 'Approve and start', pause: 'Pause', resume: 'Resume' }[action], () => void this.command(m, action), 'mission-primary'))
    }
    const panel = h('section', { class: 'mission-center' }, head,
      note(done + ' of ' + m.tasks.length + ' done · ' + m.plan.parallel + ' concurrent workers · ' + (m.plan.autonomy === 'step' ? 'Pause after dispatch' : 'Continuous')),
      h('progress', { max: m.tasks.length, value: done, 'aria-label': 'Completed tasks' }),
      m.waiting && note(m.waiting), this.timeline(m),
      h('nav', { class: 'mission-row' }, ...tabs.map(tab => button(tab, () => {
        this.tab = tab
        if (tab === 'Review') {
          const first = m.tasks.findIndex(t => t.state === 'review')
          if (first >= 0) this.index = first
        }
        this.render()
      }, this.tab === tab ? 'selected' : ''))))
    if (this.tab === 'Activity') {
      for (const e of m.events) panel.append(h('div', { class: 'mission-entry' }, h('time', {}, new Date(e.at).toLocaleString()), e.action))
    } else if (this.tab === 'Shared state') {
      panel.append(h('h3', {}, 'Constraints'), note(m.plan.constraints))
      for (const [repo, sha] of Object.entries(m.plan.bases ?? {})) panel.append(h('div', { class: 'mission-entry' }, repo, h('code', {}, sha)))
      for (const [i,t] of m.tasks.entries()) if (t.checkpoint || t.summary) {
        panel.append(h('div', { class: 'mission-entry' }, this.taskLink(m,i), h('code', {}, t.checkpoint), note(t.summary || '')))
      }
    } else {
      if (this.tab === 'Review' && !m.tasks.some(t => t.state === 'review')) panel.append(note('No tasks waiting for review.'))
      m.tasks.forEach((t,i) => {
        if (this.tab === 'Review' && t.state !== 'review') return
        const task = m.plan.tasks[i]
        const row = this.taskLink(m,i)
        row.className = 'mission-task' + (i === this.index ? ' selected' : '')
        row.replaceChildren(h('code', {}, task.id), h('span', {}, task.title, h('small', {}, task.milestone)), status(t.state))
        panel.append(row)
      })
    }
    const parts = [this.sidebar(m), panel, this.details(m)]
    const offsets = Array.from(this.el.querySelectorAll('.mission-board > *'), node => node.scrollTop)
    this.body.replaceChildren(h('div', { class: 'mission-board' }, ...parts))
    parts.forEach((node,i) => { node.scrollTop = offsets[i] ?? 0 })
  }

  private timeline(m: MissionView) {
    const chart = h('section', { class: 'mission-card' }, h('h3', {}, 'Worker timeline'))
    for (const w of m.plan.workers) {
      const lane = h('div', { class: 'mission-row' }, agentMark(w.provider), workerName(w))
      const events = m.events.filter(e => e.action.includes(' ' + w.id + ' ')).slice(0, 3).reverse()
      for (const e of events) lane.append(h('time', { title: e.action }, new Date(e.at).toLocaleTimeString([], {hour:'2-digit', minute:'2-digit'}) + ' · ' + e.action.split(' ').at(-1)))
      if (!events.length) lane.append(h('small', {}, 'No starts recorded'))
      chart.append(lane)
    }
    return chart
  }

  private taskLink(m: MissionView, i: number) {
    return button(m.plan.tasks[i].id, () => {
      this.index = i
      this.render()
      const details = this.el.querySelector<HTMLElement>('.mission-details')!
      details.scrollTop = 0
      details.focus({preventScroll: true})
    })
  }

  private details(m: MissionView) {
    const t = m.tasks[this.index]
    const task = m.plan.tasks[this.index]
    const panel = h('aside', { class: 'mission-details', tabindex: -1 },
      h('div', { class: 'mission-row' }, h('code', {}, task.id), status(t.orphaned ? 'interrupted' : t.state)),
      h('h3', {}, task.title), note(task.minutes + ' min estimate · ' + task.quota + '% quota · ' + t.attempts + ' attempts'),
      t.worker && note('Worker · ' + t.worker), h('h4', {}, 'Acceptance tests'),
      ...task.tests.map(test => note(test)), h('h4', {}, 'Owned files'), h('code', {}, task.repo),
      ...task.paths.map(path => h('code', {}, path)))
    if (task.needs.length) panel.append(h('h4', {}, 'Depends on'), h('div', { class: 'mission-row' },
      ...task.needs.map(id => this.taskLink(m,m.plan.tasks.findIndex(item => item.id === id)))))
    if (t.branch || t.checkpoint || t.summary) panel.append(h('h4', {}, 'Shared checkpoint'),
      h('code', {}, t.branch), h('code', {}, t.checkpoint), note(t.summary || ''))
    if (t.orphaned) panel.append(button('Recover task', () => void this.command(m,'recover')))
    else if (t.active) panel.append(button('Stop worker', () => void this.command(m,'cancel')))
    else if (t.state !== 'done' && m.status !== 'draft') {
      if (t.state === 'failed') panel.append(button('Retry task', () => void this.command(m,'retry')))
      const workers = h('select', { 'aria-label': 'Next worker' }, ...m.plan.workers.map(w => h('option', { value: w.id }, workerName(w))))
      panel.append(h('h4', {}, 'Next worker'), workers, button('Hand off task', () => void this.command(m,'handoff',m.plan.workers[workers.selectedIndex])))
    }
    return panel
  }
}
