import { claimSchedule, readSchedules, scheduledAgent, type Schedule } from '../shared/crewSchedules'
import { runMember } from './crewActions'
import { saveSettings } from './actions'
import { store } from './state'

const key = 'dawsha.crew.schedules.v1'

export class CrewScheduler {
  private migrated = false

  constructor(private readonly changed: () => void) {
    this.migrate()
    window.setInterval(() => this.tick(new Date()), 15_000)
  }

  get jobs(): Schedule[] {
    return store.state.settings.crewSchedules
  }

  private migrate(): void {
    if (this.migrated || !store.state.ready) return
    this.migrated = true
    let legacy: string | null = null
    try { legacy = localStorage.getItem(key) } catch { return }
    if (legacy === null) return
    if (this.jobs.length === 0) {
      const found = readSchedules(legacy)
      if (found.length > 0) this.save(found)
    }
    try { localStorage.removeItem(key) } catch { /* the key stays and is ignored next time */ }
  }

  save(next: Schedule[]): boolean {
    store.set((state) => ({ ...state, settings: { ...state.settings, crewSchedules: next } }))
    void saveSettings({ crewSchedules: next })
    this.changed()
    return true
  }

  update(job: Schedule): boolean {
    return this.save(this.jobs.map((entry) => entry.id === job.id ? job : entry))
  }

  private tick(now: Date): void {
    if (!store.state.ready) return
    this.migrate()
    for (const job of this.jobs) {
      const due = claimSchedule(job, now)
      if (!due) continue
      const { projects, crewRuns } = store.state.settings
      if (!projects.some((p) => p.id === due.projectId && p.folder === due.folder)) {
        this.update({ ...due, paused: true, issue: 'Project changed or removed. Create a new schedule.' })
        continue
      }
      if (crewRuns.some((run) => run.memberId === due.id && run.outcome === 'running')) {
        this.update({ ...due, issue: 'Skipped while the previous run was active.' })
        continue
      }
      // Persist before dispatch so a reload cannot repeat this minute's run.
      if (this.update(due)) void this.launch(due)
    }
  }

  private async launch(job: Schedule): Promise<void> {
    try {
      const result = await runMember({
        member: scheduledAgent(job), projectId: job.projectId, choice: 'default',
        fields: { task: job.prompt }, title: job.title, background: true
      })
      if (result.ok) return
    } catch {
      // Do not surface internal launcher errors or the prompt in notifications.
    }
    const current = this.jobs.find((entry) => entry.id === job.id)
    if (current) this.update({ ...current, issue: 'Could not start the run.' })
  }
}
