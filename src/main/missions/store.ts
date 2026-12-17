import { DatabaseSync } from 'node:sqlite'
import { randomUUID } from 'node:crypto'
import { agentLimits, type AgentLimitStore } from '../../shared/agentLimits'
import { impacted, overlaps, validatePlan, type MissionTask, type Plan, type VerifyStatus, type Worker } from '../../shared/missions'

export interface Claim {
  token: string
  task: MissionTask
  worker: Worker
  phase: 'work' | 'review'
}
interface Progress {
  id: string
  attempts: number
  state: 'queued' | 'review' | 'done' | 'failed'
  author?: Worker
  claim?: Claim
  next?: string
  checkpoint?: string
  summary?: string
  feedback?: string
  branch?: string
  previous?: string
  verifyStatus?: VerifyStatus
  verifyOutput?: string
  mergedAt?: number
}
interface Mission {
  id: string
  revision: number
  plan: Plan
  status: 'draft' | 'running' | 'paused' | 'complete'
  progress: Progress[]
}

export class MissionStore {
  private readonly db: DatabaseSync

  constructor(file: string) {
    this.db = new DatabaseSync(file)
    this.db.exec(`
      PRAGMA busy_timeout=3000;
      CREATE TABLE IF NOT EXISTS missions(id TEXT PRIMARY KEY, body TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS events(mission TEXT, revision INTEGER, at INTEGER, action TEXT, PRIMARY KEY(mission, revision));
      CREATE TABLE IF NOT EXISTS reservations(token TEXT PRIMARY KEY, provider TEXT, quota INTEGER, released INTEGER);
      CREATE TABLE IF NOT EXISTS checkpoints(mission TEXT, revision INTEGER, task TEXT, sha TEXT, PRIMARY KEY(mission,revision));
      CREATE TABLE IF NOT EXISTS exhausted(provider TEXT PRIMARY KEY, at INTEGER);
    `)
  }

  close() { this.db.close() }

  list(live: ReadonlySet<string> = new Set()): import('../../shared/missions').MissionView[] {
    return this.db.prepare('SELECT body FROM missions ORDER BY rowid DESC').all().map(row => {
      const m: Mission = JSON.parse(String(row.body))
      const events = this.db.prepare('SELECT at,action FROM events WHERE mission=? ORDER BY revision DESC LIMIT 100')
        .all(m.id).map(e => ({at:Number(e.at),action:String(e.action)}))
      const tasks = m.progress.map(p => ({
        state:p.claim?.phase ?? p.state, attempts:p.attempts, worker:p.claim?.worker.id ?? p.next ?? p.previous,
        active:!!p.claim, orphaned:!!p.claim && !live.has(p.claim.token),
        checkpoint:p.checkpoint, summary:p.summary, branch:p.branch,
        verifyStatus:p.verifyStatus, verifyOutput:p.verifyOutput, mergedAt:p.mergedAt
      }))
      return {id:m.id,revision:m.revision,status:m.status,plan:m.plan,tasks,events}
    })
  }

  pause(id: string) {
    this.change(id,m => {
      if (m.status !== 'running') throw new Error('Mission is not running.')
      m.status = 'paused'
      return 'Paused'
    })
  }

  resume(id: string) {
    this.change(id,m => {
      if (m.status !== 'paused' || m.progress.some(p => p.state === 'failed')) {
        throw new Error('Resolve failed tasks before resuming.')
      }
      m.status = 'running'
      return 'Resumed'
    })
  }

  checkpoint(id: string, token: string, sha: string) {
    if (!/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(sha)) throw new Error('Invalid checkpoint.')
    this.change(id,m => {
      const owner = m.progress.find(p => p.claim?.token === token)
      if (!owner) throw new Error('Stale task owner.')
      owner.checkpoint = sha
      this.db.prepare('INSERT INTO checkpoints VALUES (?,?,?,?)').run(id,m.revision+1,owner.id,sha)
      return 'Checkpoint for ' + owner.id
    })
  }

  /** Records the verification gate's result. A failed gate becomes the next worker's feedback. */
  verification(id: string, token: string, status: VerifyStatus, output: string) {
    this.change(id,m => {
      const owner = m.progress.find(p => p.claim?.token === token)
      if (!owner) throw new Error('Stale task owner.')
      owner.verifyStatus = status
      owner.verifyOutput = output.slice(0,16_384)
      if (status === 'failed') owner.feedback = ('The verification command failed on your last checkpoint. Fix the files so it passes.\n' + output).slice(0,4000)
      return status === 'pending' ? 'Verification started for ' + owner.id : 'Verification ' + status + ' for ' + owner.id
    })
  }

  merged(id: string, taskId: string, now = Date.now()) {
    this.change(id,m => {
      const p = m.progress.find(row => row.id === taskId)
      if (!p || p.state !== 'done' || !p.branch) throw new Error('Only a finished task with a branch can be merged.')
      p.mergedAt = now
      return 'Merged ' + taskId + ' into the project checkout'
    })
  }

  checkpoints(id: string) {
    return this.db.prepare('SELECT revision,task,sha FROM checkpoints WHERE mission=? ORDER BY revision').all(id)
  }

  recover(id: string, token: string, now = Date.now()) {
    this.settle(id,token,'interrupted',now)
  }

  create(plan: Plan) {
    validatePlan(plan)
    const mission: Mission = {
      id: randomUUID(), plan, revision: 0, status: 'draft',
      progress: plan.tasks.map(t => ({id:t.id, attempts:0, state:'queued'}))
    }
    this.db.prepare('INSERT INTO missions VALUES (?,?)').run(mission.id,JSON.stringify(mission))
    return mission.id
  }

  replan(id:string, revision:number, plan:Plan) {
    validatePlan(plan)
    this.change(id,m => {
      if (m.revision !== revision || m.status === 'running' || m.progress.some(p => p.claim)) {
        throw new Error('Pause and finish active work, then reload the mission.')
      }
      const changed = plan.tasks.filter(task => {
        const old = m.plan.tasks.find(t => t.id === task.id)
        return plan.constraints !== m.plan.constraints || plan.bases?.[task.repo] !== m.plan.bases?.[task.repo] ||
          JSON.stringify(old) !== JSON.stringify(task)
      })
      const reset = new Set(impacted(plan.tasks,changed.map(t => t.id)))
      m.progress = plan.tasks.map(t => {
        const old = m.progress.find(p => p.id === t.id)
        if (!old || reset.has(t.id)) return {id:t.id, state:'queued', attempts:0}
        // A new approval covers only the newly selected workers. Keep evidence and
        // authorship, but don't carry a previous manual routing override forward.
        return {...old,next:undefined}
      })
      m.plan = plan
      m.status = 'draft'
      return 'Replanned. Review the new scope before approval.'
    })
  }

  handoff(id:string,taskId:string,workerId:string) {
    this.change(id,m => {
      const p = m.progress.find(row => row.id === taskId)
      if (!p || p.claim || p.state === 'done' || m.status === 'draft' ||
          !m.plan.workers.some(w => w.id === workerId)) throw new Error('Choose an idle task and approved worker.')
      if (p.state === 'review' && p.author?.id === workerId) throw new Error('Choose an independent reviewer.')
      if (p.state === 'failed') { p.state = 'queued'; p.attempts = 0 }
      p.next = workerId
      return 'Handoff approved for ' + taskId + ' to ' + workerId
    })
  }

  retry(id:string,taskId:string) {
    this.change(id,m => {
      const p = m.progress.find(row => row.id === taskId)
      if (!p || p.claim || p.state !== 'failed') throw new Error('Choose a failed task.')
      p.state = 'queued'
      p.attempts = 0
      return 'Retry approved for ' + taskId
    })
  }

  read(id: string): Mission {
    const row = this.db.prepare('SELECT body FROM missions WHERE id=?').get(id)
    if (!row) throw new Error('Unknown mission.')
    return JSON.parse(String(row.body))
  }

  private change(id: string, edit: (m: Mission) => string | null) {
    this.db.exec('BEGIN IMMEDIATE')
    try {
      const m = this.read(id)
      const event = edit(m)
      if (event) {
        m.revision++
        this.db.prepare('UPDATE missions SET body=? WHERE id=?').run(JSON.stringify(m),id)
        this.db.prepare('INSERT INTO events VALUES (?,?,?,?)').run(id,m.revision,Date.now(),event)
      }
      this.db.exec('COMMIT')
    } catch (error) {
      this.db.exec('ROLLBACK')
      throw error
    }
  }

  approve(id: string, revision: number) {
    this.change(id,m => {
      if (m.status !== 'draft' || m.revision !== revision) throw new Error('Approval expired.')
      validatePlan(m.plan)
      if (m.progress.every(p => p.state === 'done')) m.status = 'complete'
      else if (m.progress.some(p => p.state === 'failed')) m.status = 'paused'
      else m.status = 'running'
      return 'Approved'
    })
  }

  private available(worker: Worker, task: MissionTask, reserve: number, limits: AgentLimitStore, now: number) {
    const reading = agentLimits(limits,worker.provider,now)
    if (reading.state !== 'fresh' || !reading.windows.length || reading.at === null ||
        !Number.isFinite(reading.at) || reading.at > now) return false
    const exhausted = this.db.prepare('SELECT at FROM exhausted WHERE provider=?').get(worker.provider)
    if (exhausted && Number(exhausted.at) >= reading.at) return false
    const row = this.db.prepare(`SELECT SUM(quota) AS total FROM reservations
      WHERE provider=? AND (released IS NULL OR released>=?)`).get(worker.provider,reading.at)
    const required = reserve + task.quota + Number(row?.total ?? 0)
    return reading.windows.every(w => Number.isFinite(w.percent) && w.percent >= 0 &&
      w.percent + required <= 100 && (w.resetsAt === null || w.resetsAt > now))
  }

  claim(id: string, limits: AgentLimitStore, now = Date.now(),
        eligible: (w:Worker,t:MissionTask,phase:Claim['phase']) => boolean = () => true): Claim | null {
    let result: Claim | null = null
    this.change(id,m => {
      if (m.status !== 'running' || m.progress.filter(p => p.claim).length >= m.plan.parallel) return null
      const active: Claim[] = []
      const held: MissionTask[] = []
      for (const row of this.db.prepare('SELECT body FROM missions').all()) {
        const other: Mission = JSON.parse(String(row.body))
        other.progress.forEach((p,i) => {
          if (p.claim) active.push(p.claim)
          if (p.claim || p.state === 'review') held.push(other.plan.tasks[i])
        })
      }
      const done = new Set(m.progress.filter(p => p.state === 'done').map(p => p.id))
      for (const phase of ['review','work'] as const) {
        for (const [i,p] of m.progress.entries()) {
          if (p.claim || p.state !== (phase === 'review' ? 'review' : 'queued')) continue
          const task = m.plan.tasks[i]
          if (!task.needs.every(dep => done.has(dep)) || (phase === 'work' && held.some(t => overlaps(t,task)))) continue
          const provider = m.plan.workers.find(w => w.provider === p.author?.provider)?.provider ?? m.plan.workers[0].provider
          const worker = m.plan.workers.find(w =>
            (p.next ? w.id === p.next : w.provider === provider || m.plan.allowSwitch) &&
            (phase !== 'review' || w.id !== p.author?.id) && !active.some(c => c.worker.id === w.id) &&
            eligible(w,task,phase) && this.available(w,task,m.plan.reserve,limits,now))
          if (!worker) continue
          const token = randomUUID()
          this.db.prepare('INSERT INTO reservations VALUES (?,?,?,NULL)').run(token,worker.provider,task.quota)
          delete p.next
          if (phase === 'work') {
            p.author = worker
            p.attempts++
            delete p.verifyStatus
            delete p.verifyOutput
            delete p.mergedAt
          }
          result = p.claim = {token,task,worker,phase}
          if (m.plan.autonomy === 'step') m.status = 'paused'
          return phase + ' started by ' + worker.id + ' for ' + p.id
        }
      }
      return null
    })
    return result
  }

  finish(id: string, token: string, outcome: 'passed' | 'failed' | 'quota' | 'unavailable', now = Date.now(), summary?:string, branch?:string) {
    this.settle(id,token,outcome,now,summary,branch)
  }

  private settle(id: string, token: string, outcome: 'passed' | 'failed' | 'interrupted' | 'quota' | 'unavailable', now: number,
                 summary?:string, branch?:string) {
    this.change(id,m => {
      if (outcome === 'interrupted' && m.status !== 'paused') throw new Error('Pause before recovery.')
      const p = m.progress.find(item => item.claim?.token === token)
      if (!p?.claim) throw new Error('Stale task owner.')
      const phase = p.claim.phase
      p.previous = p.claim.worker.id
      if (summary) p.summary = summary.slice(0,2000)
      if (phase === 'review' && outcome === 'failed') p.feedback = p.summary
      if (outcome === 'passed') delete p.feedback
      if (branch) p.branch = branch
      if (outcome === 'quota') this.db.prepare('INSERT OR REPLACE INTO exhausted VALUES (?,?)').run(p.claim.worker.provider,now)
      // Nothing was judged: the attempt does not count.
      if ((outcome === 'quota' || outcome === 'unavailable') && phase === 'work') p.attempts--
      this.db.prepare('UPDATE reservations SET released=? WHERE token=?').run(now,token)
      delete p.claim
      if (p.verifyStatus === 'pending') { delete p.verifyStatus; delete p.verifyOutput }
      if (outcome === 'passed') p.state = phase === 'review' ? 'done' : 'review'
      // A review that was interrupted or could not run is still waiting for a review, not more work.
      else if (outcome === 'unavailable' || (outcome === 'interrupted' && phase === 'review')) p.state = phase === 'review' ? 'review' : 'queued'
      else if (outcome !== 'quota') p.state = p.attempts <= m.plan.retries ? 'queued' : 'failed'
      if (m.progress.every(item => item.state === 'done')) m.status = 'complete'
      else if (p.state === 'failed' || outcome === 'unavailable') m.status = 'paused'
      return phase + ' ' + outcome + ' for ' + p.id
    })
  }
}
