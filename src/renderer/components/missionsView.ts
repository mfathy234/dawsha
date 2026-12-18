import { agentLimits, type AgentLimitStore } from '../../shared/agentLimits'
import { workerPreset } from '../../shared/missionWorkers'
import type { MissionAction, MissionDiff, MissionView, Worker } from '../../shared/missions'
import { api } from '../api'
import { h } from '../dom'
import { canInspect, canMerge, duration, mergeConfirmation, milestoneLabel, milestones, nextAction, openNeeds, prerequisiteText, taskKey, taskWord, verifyCommands, verifyWord } from '../missionBoard'
import { missionWizard } from '../missionWizard'
import { store } from '../state'
import { agentMark } from './agentMark'
import { confirmDialog } from './dialogs'
import { toast } from './toast'
import './missions.css'

const button = (label: string, click: () => void, cls = '') =>
  h('button', { type: 'button', class: cls, onClick: click }, label)
const note = (text: string) => h('p', { class: 'mission-help' }, text)
const status = (text: string, key = text) => h('span', { class: 'mission-status', 'data-state': key }, text)
const tabs = ['Tasks', 'Review', 'Activity', 'Shared state'] as const
function workerName(worker: Worker) {
  const name = workerPreset(worker.id)?.name
  return (name || worker.id) + ' · ' + (worker.model || worker.provider)
}

const taskHeading = (title: string) => title.trim().split('\n')[0] || title
const taskBody = (title: string) => title.trim().split('\n').slice(1).join('\n').trim()
const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)
const workerLabel = (m: MissionView, id: string) => {
  const worker = m.plan.workers.find(w => w.id === id)
  return worker ? workerName(worker) : id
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
  private readonly diffs = new Map<string, MissionDiff>()
  private shownDiff = ''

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
      this.limits = { claude: known?.claude ?? undefined, codex: known?.codex ?? undefined, agy: known?.agy ?? undefined }
      const signature = JSON.stringify([missions.map(m => [m.id, m.revision, m.waiting, m.tasks.map(t => [t.verifyStatus, t.mergedAt])]), this.limits])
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

  private async command(m: MissionView, action: MissionAction, worker?: Worker, index = this.index) {
    const task = m.plan.tasks[index]
    const commands = action === 'approve' ? verifyCommands(m) : []
    const prompts = {
      pause: 'Pause new assignments? Active workers will finish their current assignment.',
      approve: 'Start the approved workers? They can send task details, constraints and the contents of owned files to ' +
        m.plan.workers.map(workerName).join(', ') + '. Changes stay on local task branches. Acceptance criteria are reviewed, not executed as commands.' +
        (commands.length ? ' These commands will run on this computer, in a clean checkout of each result:' : ''),
      resume: 'Allow the next eligible work or review to start using your saved settings?',
      handoff: 'Send the task and its available checkpoint to ' + (worker && workerName(worker)) + ' on its next run?',
      recover: 'Only recover if you have confirmed the previous worker has stopped. Unfinished changes may need review.',
      cancel: 'Stop the active worker and pause the mission? Unsaved output may be lost.',
      retry: 'Queue another attempt using the approved file list and workers?'
    }
    const name = task ? task.title.trim().split('\n')[0] || task.id : m.plan.title
    const labels = {
      pause: `Pause ${m.plan.title}`, approve: commands.length ? `Start ${m.plan.title} and run ${commands.length} ${commands.length === 1 ? 'command' : 'commands'}` : `Start ${m.plan.title}`, resume: `Resume ${m.plan.title}`,
      handoff: `Hand off ${name}`, recover: `Recover ${name}`, cancel: `Stop worker on ${name}`, retry: `Retry ${name}`
    }
    const onTask = action === 'handoff' || action === 'recover' || action === 'cancel' || action === 'retry'
    if (!await confirmDialog({ title: onTask ? `${name} · ${m.plan.title}` : m.plan.title, body: prompts[action], content: commands.length ? h('ul', { class: 'mission-commands' }, ...commands.map(v => h('li', {}, h('b', {}, v.id + ': '), h('code', { dir: 'ltr' }, v.command)))) : undefined, confirmLabel: labels[action], danger: action === 'cancel' })) return
    try {
      await api.missions.command(m.id, m.revision, action, task?.id, worker?.id)
    } catch (error) { toast(String(error)) }
    await this.load()
  }

  private picker(m: MissionView) {
    return h('div', { class: 'mission-row mission-picker' }, button('New mission', () => this.edit()),
      ...this.missions.map(item => button(item.plan.title, () => {
        this.select(item.id)
        this.render()
      }, item === m ? 'selected' : '')))
  }

  private capacity(m: MissionView) {
    const capacity = h('section', { class: 'mission-capacity' }, h('h4', {}, 'Model capacity'))
    for (const provider of new Set(m.plan.workers.map(w => w.provider))) {
      const limit = agentLimits(this.limits, provider, Date.now())
      const left = limit.state === 'fresh' && limit.windows.length ? Math.max(0, 100 - Math.max(...limit.windows.map(w => w.percent))) : null
      capacity.append(h('div', { class: 'mission-row' }, agentMark(provider), provider, h('small', {}, left === null ? 'No fresh reading' : Math.floor(left) + '% left')))
      if (left !== null) capacity.append(h('progress', { max: 100, value: left, 'aria-label': provider + ' remaining quota' }))
    }
    capacity.append(note(m.plan.reserve + '% reserved · ' + (m.plan.allowSwitch ? 'Automatic routing' : 'Manual handoffs')))
    return capacity
  }

  private primary(m: MissionView) {
    const failed = m.tasks.findIndex(t => t.state === 'failed')
    if (failed >= 0) {
      return button('Retry ' + m.plan.tasks[failed].id, () => {
        this.index = failed
        void this.command(m, 'retry', undefined, failed)
      }, 'mission-primary')
    }
    if (m.status === 'complete') return null
    const action = m.status === 'draft' ? 'approve' : m.status === 'running' ? 'pause' : 'resume'
    return button({ approve: 'Approve and start', pause: 'Pause', resume: 'Resume' }[action], () => void this.command(m, action), 'mission-primary')
  }

  private header(m: MissionView) {
    const done = m.tasks.filter(t => t.state === 'done').length
    const active = m.tasks.filter(t => t.active).length
    const actions = h('span', { class: 'mission-row' })
    if (m.status !== 'running' && !m.tasks.some(t => t.active)) actions.append(button('Edit plan', () => this.edit(m)))
    const primary = this.primary(m)
    if (primary) actions.append(primary)
    const mode = m.plan.autonomy === 'step' ? 'pauses after each dispatch' : 'continuous'
    const workers = m.status === 'draft' ? m.plan.parallel + (m.plan.parallel === 1 ? ' worker' : ' workers') + ' at a time once started' : active + (active === 1 ? ' worker running' : ' workers running')
    const word = m.tasks.some(t => t.state === 'failed') ? 'paused' : m.status
    return [h('div', { class: 'mission-hero' },
      h('div', { class: 'mission-head' }, h('h2', { dir: 'auto' }, m.plan.title), actions),
      h('p', { class: 'mission-meta' }, status(sentence(word), word), ', ' + done + ' of ' + m.tasks.length + ' tasks done, ' + workers + ', ' + mode),
      h('div', { class: 'mission-ring' }, ...milestones(m).map(g => h('div', { class: 'mission-seg' },
        h('div', { class: 'mission-bar', role: 'img', 'aria-label': g.indexes.length ? (g.segments.done ?? 0) + ' of ' + g.indexes.length + ' done' : 'No tasks' }, ...(['done', 'review', 'work', 'failed'] as const).filter(k => g.segments[k]).map(k =>
          h('i', { class: 'seg-' + k, style: 'width:' + (g.segments[k] / g.indexes.length * 100) + '%' }))),
        h('span', {}, milestoneLabel(g.name))))))]
  }

  private callout(m: MissionView) {
    const next = nextAction(m)
    if (!next) return null
    const title = next.bad ? 'A task needs a decision' : m.status === 'draft' ? 'Ready when you are' : 'Next'
    return h('div', { class: 'mission-callout' + (next.bad ? ' bad' : '') }, h('p', {}, h('b', {}, title), h('span', {}, next.text)))
  }

  private taskRow(m: MissionView, i: number) {
    const task = m.plan.tasks[i]
    const key = taskKey(m, i)
    const row = h('button', { type: 'button', class: 'mission-task' + (i === this.index ? ' selected' : ''), 'aria-pressed': String(i === this.index), onClick: () => this.focusTask(i) },
      h('span', { class: 'mission-task-title', dir: 'auto' }, taskHeading(task.title)),
      status(taskWord(m, i), key),
      h('span', { class: 'mission-task-meta' }, h('span', {}, task.id), h('span', {}, prerequisiteText(m, i)),
        m.tasks[i].worker && h('span', {}, workerLabel(m, m.tasks[i].worker!)), h('span', {}, duration(task.minutes) + ', ' + task.quota + '% quota')))
    return row
  }

  private groupList(m: MissionView, review: boolean) {
    const nodes: HTMLElement[] = []
    for (const g of milestones(m)) {
      const indexes = g.indexes.filter(i => !review || m.tasks[i].state === 'review')
      if (!indexes.length) continue
      nodes.push(h('div', { class: 'mission-milestone' }, h('span', {}, g.name),
        h('small', {}, g.indexes.length + (g.indexes.length > 1 ? ' tasks' : ' task') + ', about ' + duration(g.minutes))))
      for (const i of indexes) nodes.push(this.taskRow(m, i))
    }
    return nodes
  }

  private tabContent(m: MissionView) {
    if (this.tab === 'Activity') {
      return m.events.map(e => h('div', { class: 'mission-entry' }, h('time', {}, new Date(e.at).toLocaleString()), e.action))
    }
    if (this.tab === 'Shared state') {
      const nodes: (HTMLElement | false)[] = [h('h3', {}, 'Constraints'), note(m.plan.constraints)]
      for (const [repo, sha] of Object.entries(m.plan.bases ?? {})) nodes.push(h('div', { class: 'mission-entry' }, repo, h('code', {}, sha)))
      for (const [i, task] of m.tasks.entries()) if (task.checkpoint || task.summary) {
        nodes.push(h('div', { class: 'mission-entry' }, this.taskLink(m, i), h('code', {}, task.checkpoint), note(task.summary || '')))
      }
      return nodes.filter((n): n is HTMLElement => !!n)
    }
    const review = this.tab === 'Review'
    if (review && !m.tasks.some(task => task.state === 'review')) return [note('No tasks waiting for review.')]
    return this.groupList(m, review)
  }

  private render() {
    const m = this.missions.find(item => item.id === this.id)
    if (!m) return
    if (this.index >= m.tasks.length) this.index = 0
    const nav = h('nav', { class: 'mission-row mission-tabs' }, ...tabs.map(tab => button(tab, () => {
      this.tab = tab
      if (tab === 'Review') {
        const first = m.tasks.findIndex(task => task.state === 'review')
        if (first >= 0) this.index = first
      }
      this.render()
    }, this.tab === tab ? 'selected' : '')))
    const main = h('section', { class: 'mission-center' }, this.picker(m), ...this.header(m), this.callout(m), nav, ...this.tabContent(m))
    const parts = [main, this.details(m)]
    const offsets = Array.from(this.el.querySelectorAll('.mission-board > *'), node => node.scrollTop)
    this.body.replaceChildren(h('div', { class: 'mission-board' }, ...parts))
    parts.forEach((node, i) => { node.scrollTop = offsets[i] ?? 0 })
  }

  private timeline(m: MissionView) {
    const chart = h('section', { class: 'mission-card' }, h('h4', {}, 'Worker timeline'))
    for (const w of m.plan.workers) {
      const lane = h('div', { class: 'mission-row' }, agentMark(w.provider), workerName(w))
      const events = m.events.filter(e => e.action.includes(' ' + w.id + ' ')).slice(0, 3).reverse()
      for (const e of events) lane.append(h('time', { title: e.action }, new Date(e.at).toLocaleTimeString([], {hour:'2-digit', minute:'2-digit'}) + ' · ' + e.action.split(' ').at(-1)))
      if (!events.length) lane.append(h('small', {}, 'No starts recorded'))
      chart.append(lane)
    }
    return chart
  }

  private focusTask(i: number) {
    this.index = i
    this.render()
    const details = this.el.querySelector<HTMLElement>('.mission-details')!
    details.scrollTop = 0
    details.focus({preventScroll: true})
  }

  private taskLink(m: MissionView, i: number) {
    return button(m.plan.tasks[i].id, () => this.focusTask(i))
  }

  private facts(m: MissionView, i: number) {
    const task = m.plan.tasks[i]
    const t = m.tasks[i]
    const open = openNeeds(m, i)
    const row = (label: string, ...value: (string | Node)[]) => [h('dt', {}, label), h('dd', {}, ...value)]
    const needs = task.needs.length
      ? h('div', { class: 'mission-chips' }, ...task.needs.map(id => this.taskLink(m, m.plan.tasks.findIndex(item => item.id === id))))
      : 'Nothing'
    return h('dl', { class: 'mission-facts' },
      ...row('Worker', t.worker ? workerLabel(m, t.worker) : 'Not assigned yet'),
      ...row('Estimate', duration(task.minutes) + ', ' + task.quota + '% of the quota window'),
      ...row('Attempts', t.attempts + ' of ' + (m.plan.retries + 1)),
      ...row('Waits for', open.length ? open.join(', ') : 'Nothing'),
      ...row('Depends on', needs))
  }

  private verification(m: MissionView, i: number) {
    const t = m.tasks[i]
    const command = m.plan.tasks[i].verifyCommand
    if (!command) return []
    const nodes: HTMLElement[] = [h('h4', {}, 'Verification command'), h('code', { class: 'mission-verify-command' }, command)]
    if (t.verifyStatus) nodes.push(h('p', { class: 'mission-verify', 'data-state': t.verifyStatus }, verifyWord(t.verifyStatus)))
    else nodes.push(note('Runs after the worker saves its result.'))
    if (t.verifyOutput) nodes.push(h('details', { class: 'mission-log' }, h('summary', {}, 'Output'), h('pre', {}, t.verifyOutput)))
    return nodes
  }

  private branchTools(m: MissionView, i: number) {
    if (!canInspect(m, i)) return []
    const task = m.plan.tasks[i]
    const t = m.tasks[i]
    const key = m.id + '/' + task.id
    const nodes: HTMLElement[] = [h('h4', {}, 'Changes on this branch')]
    const row = h('div', { class: 'mission-row' }, button('Inspect diff', () => void this.inspect(m, i)))
    if (t.mergedAt) nodes.push(h('p', { class: 'mission-merged' }, 'Merged into your project on ' + new Date(t.mergedAt).toLocaleString()))
    else if (canMerge(m, i)) row.append(button('Merge into checkout', () => void this.merge(m, i), 'mission-primary'))
    nodes.push(row)
    if (!t.mergedAt && !canMerge(m, i)) nodes.push(note('Merge becomes available after the reviewer accepts this task.'))
    const diff = this.diffs.get(key)
    if (diff && this.shownDiff === key) nodes.push(this.diffView(diff))
    return nodes
  }

  private diffView(diff: MissionDiff) {
    const files = diff.files.map(f => h('details', { class: 'mission-log' },
      h('summary', {}, f.path + ' (' + f.status + ')'), h('pre', { class: 'mission-patch' }, f.patch || 'No text changes.')))
    return h('div', { class: 'mission-diff' }, h('pre', { class: 'mission-patch' }, diff.stat || 'No changes.'), ...files,
      ...(diff.truncated ? [note('Large diffs are shortened here. Review the full change with git in your project.')] : []))
  }

  private async fetchDiff(m: MissionView, i: number, fresh = false) {
    const task = m.plan.tasks[i]
    const key = m.id + '/' + task.id
    const cached = this.diffs.get(key)
    if (cached && !fresh && cached.checkpoint === m.tasks[i].checkpoint) return cached
    const diff = await api.missions.diff(m.id, task.id)
    this.diffs.set(key, diff)
    return diff
  }

  private async inspect(m: MissionView, i: number) {
    try {
      await this.fetchDiff(m, i, true)
      this.shownDiff = m.id + '/' + m.plan.tasks[i].id
      this.render()
    } catch (error) { toast('Could not read the branch. ' + String(error)) }
  }

  private async merge(m: MissionView, i: number) {
    const task = m.plan.tasks[i]
    const name = taskHeading(task.title)
    try {
      const diff = await this.fetchDiff(m, i, true)
      if (!diff.target) throw new Error('Check out a branch in the project first. It is on a detached HEAD.')
      const text = mergeConfirmation(name, diff.branch, diff.target)
      if (!await confirmDialog({ ...text, danger: false })) return
      const result = await api.missions.merge(m.id, task.id)
      toast('Merged ' + result.branch + ' into ' + result.target + '.')
    } catch (error) { toast(String(error)) }
    this.signature = ''
    await this.load()
  }

  private actions(m: MissionView, i: number) {
    const t = m.tasks[i]
    const nodes: HTMLElement[] = []
    if (t.orphaned) nodes.push(button('Recover task', () => void this.command(m, 'recover')))
    else if (t.active) nodes.push(button('Stop worker', () => void this.command(m, 'cancel')))
    else if (t.state !== 'done' && m.status !== 'draft') {
      if (t.state === 'failed') nodes.push(button('Retry task', () => void this.command(m, 'retry')))
      const workers = h('select', { 'aria-label': 'Next worker' }, ...m.plan.workers.map(w => h('option', { value: w.id }, workerName(w))))
      nodes.push(h('h4', {}, 'Next worker'), workers, button('Hand off task', () => void this.command(m, 'handoff', m.plan.workers[workers.selectedIndex])))
    }
    return nodes
  }

  private details(m: MissionView) {
    const i = this.index
    const t = m.tasks[i]
    const task = m.plan.tasks[i]
    const repo = task.repo.split(/[\\/]/).filter(Boolean).at(-1) || task.repo
    const panel = h('aside', { class: 'mission-details', tabindex: -1 },
      h('h3', { dir: 'auto' }, taskHeading(task.title)),
      h('div', { class: 'mission-row' }, status(taskWord(m, i), taskKey(m, i)), h('small', {}, task.id + ', ' + task.milestone)),
      taskBody(task.title) && note(taskBody(task.title)), t.summary && note(t.summary), this.facts(m, i),
      h('h4', {}, 'Acceptance tests, checked by a reviewer'), h('ul', { class: 'mission-list' }, ...task.tests.map(test => h('li', {}, test))),
      h('h4', {}, 'Owned files in ' + repo), h('div', { class: 'mission-chips' }, ...task.paths.map(path => h('code', {}, path))))
    if (t.branch || t.checkpoint) panel.append(note('Checkpoint ' + (t.checkpoint ?? '') + ' on ' + (t.branch ?? '')))
    panel.append(...this.verification(m, i), ...this.branchTools(m, i), ...this.actions(m, i), this.timeline(m), this.capacity(m))
    return panel
  }
}
