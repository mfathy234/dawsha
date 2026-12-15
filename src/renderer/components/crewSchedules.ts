import { cadences, type Schedule } from '../../shared/crewSchedules'
import type { CrewRun } from '../../shared/crew'
import { AVATAR_LABELS, formatCost, formatSpan } from '../../shared/crewLive'
import { focusPane } from '../actions'
import { paneOfRun } from '../crewLive'
import { CrewScheduler } from '../crewScheduler'
import { h } from '../dom'
import { newId, store, type AppState } from '../state'
import { confirmDialog, present } from './dialogs'
import { selectMenu } from './selectMenu'
import { pageHeader } from './pageHeader'
import './crewSchedules.css'

function button(label: string, click: () => void, style = ''): HTMLButtonElement {
  return h('button', { type: 'button', class: 'btn ' + style, onClick: click }, label)
}

function scheduleDialog(): Promise<Schedule | null> {
  const { settings, panes, focusedId } = store.state
  const title = h('input', { class: 'text-input', required: true, maxlength: 80, placeholder: 'Morning review' })
  const project = h('select', { 'aria-label': 'Project' }, ...settings.projects.map((p) => h('option', { value: p.id }, p.name)))
  const current = panes.find((p) => p.id === focusedId)?.projectId
  if (settings.projects.some((p) => p.id === current)) project.value = current!
  const cadence = h('select', { 'aria-label': 'Repeat' }, ...cadences.map((day) => h('option', { value: day }, day)))
  const time = h('input', { class: 'text-input', type: 'time', value: '09:00', required: true })
  const prompt = h('textarea', { class: 'text-input', rows: 4, maxlength: 4000, required: true, placeholder: 'Review recent changes and flag regressions.' })
  const error = h('div', { role: 'alert', class: 'crew-muted' })
  const row = (name: string, input: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement): HTMLElement[] => {
    input.id = 'schedule-' + name.toLowerCase()
    return [h('label', { for: input.id }, name), input instanceof HTMLSelectElement ? selectMenu(input) : input]
  }
  const form = h('form', { class: 'dialog crew-dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'New schedule' },
    h('h2', {}, 'New schedule'),
    h('p', { class: 'dialog-hint' }, 'Claude runs in plan mode in a background pane. Prompts are saved locally. Leave out secrets.'),
    h('div', { class: 'crew-dlg-grid' }, ...row('Name', title), ...row('Project', project), ...row('Repeat', cadence), ...row('Time', time), ...row('Prompt', prompt)),
    error,
    h('div', { class: 'dialog-actions' }, button('Cancel', () => shown.finish(null), 'ghost'),
      h('button', { class: 'btn primary', type: 'submit' }, 'Create schedule')))
  const shown = present<Schedule | null>(form, null, title)
  form.addEventListener('submit', (event) => {
    event.preventDefault()
    const selected = settings.projects.find((p) => p.id === project.value)
    const day = cadences.find((c) => c === cadence.value)
    if (!selected || !day || !title.value.trim() || !prompt.value.trim()) {
      error.textContent = 'Choose a project and fill in all fields.'
      return
    }
    shown.finish({
      id: 'schedule-' + newId(), projectId: selected.id, folder: selected.folder,
      title: title.value.trim(), prompt: prompt.value.trim(), cadence: day, time: time.value,
      paused: false, issue: '', lastDay: ''
    })
  })
  return shown.result
}

export class CrewSchedules {
  readonly el = h('section', { class: 'crew-schedules', hidden: true })
  private readonly scheduler = new CrewScheduler(() => this.render(store.state))
  private mode: 'Schedules' | 'Monitor' | null = null
  private signature = ''

  show(mode: 'Schedules' | 'Monitor' | null): void {
    this.mode = mode
    this.el.hidden = !mode
    this.el.scrollTop = 0
    this.render(store.state)
  }

  render(state: AppState): void {
    if (!this.mode) return
    const { projects, crewRuns } = state.settings
    const jobs = this.scheduler.jobs
    const signature = JSON.stringify([this.mode, jobs, projects, crewRuns, state.crewStates, state.panes.map((p) => p.id)])
    if (signature === this.signature) return
    this.signature = signature
    const schedules = this.mode === 'Schedules'
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
    const create = button('+ New schedule', () => void this.create(), 'primary')
    create.disabled = !projects.length
    const runs = schedules ? crewRuns.filter((r) => r.memberId.startsWith('schedule-')) : crewRuns
    const active = runs.filter((r) => r.outcome === 'running')
    this.el.replaceChildren(pageHeader({
      title: this.mode,
      subtitle: schedules ? zone + ' · Runs only while Dawsha is open. Missed times are skipped.' : active.length + ' active · All projects',
      actions: schedules ? create : null
    }))
    if (schedules) {
      if (!jobs.length) this.note(projects.length ? 'Schedule a recurring review with Claude in plan mode.' : 'Add a project to create your first schedule.')
      for (const job of jobs) this.el.append(this.jobRow(job, state))
    } else {
      this.heading('Active runs')
      if (!active.length) this.note('No agents are running.')
      for (const run of active) this.el.append(this.runRow(run, state))
    }
    this.heading('Run history')
    const history = schedules ? runs : runs.filter((r) => r.outcome !== 'running')
    if (!history.length) this.note(schedules ? 'Scheduled runs will appear here.' : 'Finished agent runs will appear here.')
    for (const run of history) this.el.append(this.runRow(run, state))
  }

  private heading(text: string): void {
    this.el.append(h('h2', { class: 'schedule-heading' }, text))
  }

  private note(text: string): void {
    this.el.append(h('p', { class: 'schedule-note' }, text))
  }

  private async create(): Promise<void> {
    const job = await scheduleDialog()
    if (job) this.scheduler.save([...this.scheduler.jobs, job])
  }

  private async remove(job: Schedule): Promise<void> {
    if (await confirmDialog({ title: 'Delete ' + job.title + '?', body: 'Active runs and history will be kept.', confirmLabel: 'Delete' })) {
      this.scheduler.save(this.scheduler.jobs.filter((entry) => entry.id !== job.id))
    }
  }

  private jobRow(job: Schedule, state: AppState): HTMLElement {
    const project = state.settings.projects.find((p) => p.id === job.projectId && p.folder === job.folder)
    const last = state.settings.crewRuns.find((run) => run.memberId === job.id)
    const toggle = button(job.paused ? 'Resume' : 'Pause', () => this.scheduler.update({ ...job, paused: !job.paused }))
    toggle.disabled = !project
    const status = !project ? 'Project unavailable' : job.paused ? 'Paused' : job.issue || (last?.outcome === 'running' ? 'Running' : 'Scheduled')
    return h('div', { class: 'schedule-row' },
      h('div', { class: 'schedule-copy' }, h('strong', {}, job.title), h('span', {}, 'Claude · ' + (project?.name ?? job.folder)),
        h('details', {}, h('summary', {}, 'Prompt'), h('p', {}, job.prompt))),
      h('span', {}, job.cadence + ' · ' + job.time),
      h('span', { class: project && !job.paused && !job.issue ? 'schedule-ok' : 'crew-muted' }, status),
      h('div', { class: 'schedule-actions' }, toggle, button('Delete', () => void this.remove(job), 'ghost')))
  }

  private runRow(run: CrewRun, state: AppState): HTMLElement {
    const pane = paneOfRun(run.id)
    const live = pane && state.crewStates[pane.id]
    const outcome = run.outcome === 'running' && live ? AVATAR_LABELS[live] : run.outcome === 'done' ? 'Completed' : run.outcome
    return h('div', { class: 'schedule-row' },
      h('div', { class: 'schedule-copy' }, h('strong', {}, run.title), h('span', {}, run.memberName + ' · ' + run.projectName)),
      h('div', { class: 'schedule-copy' }, new Date(run.startedAt).toLocaleString(), run.endedAt ? h('span', {}, formatSpan(run.endedAt - run.startedAt) + ' · ' + formatCost(run.costUsd)) : null),
      h('span', { class: 'schedule-status ' + (run.outcome === 'done' ? 'schedule-ok' : '') }, outcome),
      pane ? button('Open session', () => focusPane(pane.id)) : null)
  }
}
