import { claimSchedule, readSchedules, scheduledAgent, type Schedule } from '../shared/crewSchedules'
import { runMember } from './crewActions'
import { store } from './state'
import { toast } from './components/toast'

const key = 'dawsha.crew.schedules.v1'

export class CrewScheduler {
  jobs: Schedule[] = []

  constructor(private readonly changed: () => void) {
    try {
      this.jobs = readSchedules(localStorage.getItem(key))
    } catch {
      toast('Local schedules could not be loaded.', 'error')
    }
    window.setInterval(() => this.tick(new Date()), 15_000)
  }

  save(next: Schedule[]): boolean {
    try {
      localStorage.setItem(key, JSON.stringify(next))
    } catch {
      toast('Could not save schedules on this device.', 'error')
      return false
    }
    this.jobs = next
    this.changed()
    return true
  }

  update(job: Schedule): boolean {
    return this.save(this.jobs.map((entry) => entry.id === job.id ? job : entry))
  }

  private tick(now: Date): void {
    if (!store.state.ready) return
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
