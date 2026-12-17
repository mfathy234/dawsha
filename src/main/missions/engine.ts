import type { AgentLimitStore } from '../../shared/agentLimits'
import type { MissionAction, MissionTask, MissionView, Worker } from '../../shared/missions'
import type { Claim, MissionStore } from './store'
import { runVerification, sweepVerifyDirs, type VerifyInput, type VerifyResult } from './verify'

type Permission = (worker:Worker,task:MissionTask,phase:Claim['phase']) => {instructions:string;model:string} | null
type Execute = (input: Claim & {
  missionId:string
  constraints:string
  base:string
  checkpoint?:string
  feedback?:string
  dependencies:string[]
  instructions:string
  rootDir:string
  signal:AbortSignal
}) => Promise<{outcome:'passed'|'failed'|'quota'|'unavailable';summary:string;sha?:string;branch?:string}>

export class MissionEngine {
  private readonly active = new Map<string,AbortController>()
  private readonly waiting = new Map<string,string>()
  private readonly interval: ReturnType<typeof setInterval>
  private closed = false
  private dispatching = false
  private requested = false

  constructor(
    private readonly store:MissionStore,
    private readonly rootDir:string,
    private readonly limits:()=>Promise<AgentLimitStore>,
    private readonly permission:Permission,
    private readonly execute:Execute,
    private readonly verify:(input:VerifyInput)=>Promise<VerifyResult> = runVerification
  ) {
    // Never attach a second writer to an interrupted worktree on startup.
    for (const m of store.list()) {
      if (m.status === 'running' && m.tasks.some(t => t.active)) store.pause(m.id)
    }
    void sweepVerifyDirs(rootDir,[...new Set(store.list().flatMap(m => Object.keys(m.plan.bases ?? {})))]).catch(()=>undefined)
    this.interval = setInterval(()=>this.request(),30_000)
    this.interval.unref()
    this.request()
  }

  list(): MissionView[] {
    return this.store.list(new Set(this.active.keys())).map(m => ({
      ...m,waiting:m.status === 'running' ? this.waiting.get(m.id) : undefined
    }))
  }

  command(id:string,revision:number,action:MissionAction,taskId?:string,workerId?:string) {
    const m = this.store.read(id)
    if (m.revision !== revision) throw new Error('Mission changed. Refresh and try again.')
    const task = m.progress.find(p => p.id === taskId)
    switch (action) {
      case 'approve': this.store.approve(id,revision); break
      case 'pause': this.store.pause(id); break
      case 'resume':
        if (m.progress.some(p => p.claim && !this.active.has(p.claim.token))) throw new Error('Recover interrupted tasks first.')
        if (m.progress.some(p => p.claim && this.active.get(p.claim.token)?.signal.aborted)) throw new Error('Wait for workers to stop.')
        this.store.resume(id)
        break
      case 'cancel':
        if (taskId !== undefined && !task?.claim) throw new Error('Choose a running worker.')
        if (m.status === 'running') this.store.pause(id)
        for (const p of task ? [task] : m.progress) if (p.claim) this.active.get(p.claim.token)?.abort()
        break
      case 'recover':
        if (!task?.claim || this.active.has(task.claim.token)) throw new Error('Select an interrupted task.')
        this.store.recover(id,task.claim.token)
        break
      case 'retry':
        this.store.retry(id,taskId ?? '')
        break
      case 'handoff': {
        const worker = m.plan.workers.find(w=>w.id===workerId)
        const definition = m.plan.tasks.find(t=>t.id===taskId)
        if (!definition || !worker || !this.permission(worker,definition,task?.state==='review'?'review':'work')) {
          throw new Error('Choose an eligible worker with permission to perform this task.')
        }
        this.store.handoff(id,definition.id,worker.id)
        break
      }
      default: throw new Error('Unknown mission command.')
    }
    this.request()
  }

  close() {
    this.closed = true
    clearInterval(this.interval)
    for (const controller of this.active.values()) controller.abort()
    this.store.close()
  }

  private request() {
    if (this.closed) return
    this.requested = true
    if (this.dispatching) return
    this.dispatching = true
    void this.dispatch().catch(()=>{
      if (this.closed) return
      for (const m of this.store.list()) if (m.status === 'running') {
        this.waiting.set(m.id,'Unable to dispatch. Checking again in 30 seconds.')
      }
    }).finally(()=>{
      this.dispatching = false
      if (this.requested) this.request()
    })
  }

  private async dispatch() {
    this.requested = false
    const missions = this.store.list().filter(m => m.status === 'running')
    if (!missions.length) return
    const limits = await this.limits()
    if (this.closed) return
    for (const m of missions) {
      this.waiting.delete(m.id)
      for (let i=0;i<m.plan.parallel;i++) {
        const claim = this.store.claim(m.id,limits,Date.now(),(...args)=>!!this.permission(...args))
        if (!claim) {
          if (!this.store.read(m.id).progress.some(p=>p.claim)) {
            this.waiting.set(m.id,'Waiting for fresh quota, an eligible worker or a free path. Check the reserve and reviewer permissions.')
          }
          break
        }
        const controller = new AbortController()
        this.active.set(claim.token,controller)
        void this.run(m.id,claim,controller.signal).catch(()=>{
          // If a transaction fails, keep ownership recorded for explicit recovery.
          try { this.store.pause(m.id) } catch { /* Already paused or storage unavailable. */ }
        }).finally(()=>{
          this.active.delete(claim.token)
          this.request()
        })
      }
    }
  }

  private async run(id:string,claim:Claim,signal:AbortSignal) {
    try {
      const {plan,progress} = this.store.read(id)
      const {task,phase,worker,token} = claim
      const member = this.permission(worker,task,phase)
      const base = plan.bases?.[task.repo]
      if (!member || !base) throw new Error('Missing approved context.')
      const {checkpoint,feedback} = progress.find(p=>p.id===task.id)!
      const ancestry = new Set(task.needs)
      const byId = new Map(plan.tasks.map(t=>[t.id,t]))
      for (const dep of ancestry) {
        for (const ancestor of byId.get(dep)!.needs) ancestry.add(ancestor)
      }
      const dependencies = progress.flatMap((p,i)=>
        plan.tasks[i].repo === task.repo && ancestry.has(p.id) && p.checkpoint ? [p.checkpoint] : [])
      const result = await this.execute({
        ...claim,worker:{...worker,model:member.model},missionId:id,rootDir:this.rootDir,signal,
        instructions:member.instructions,constraints:plan.constraints,base,checkpoint,dependencies,feedback
      })
      if (this.closed) return
      if (signal.aborted) { this.store.recover(id,token); return }
      if (result.sha && phase === 'work') this.store.checkpoint(id,token,result.sha)
      if (phase === 'work' && result.outcome === 'passed' && !result.sha) throw new Error('Missing checkpoint.')
      const gate = phase === 'work' && result.outcome === 'passed' && result.sha && task.verifyCommand
        ? await this.gate(id,token,task.repo,result.sha,task.verifyCommand,signal) : null
      if (this.closed) return
      if (signal.aborted) { this.store.recover(id,token); return }
      this.store.finish(id,token,gate?.outcome ?? result.outcome,Date.now(),gate?.summary ?? result.summary,result.branch)
    } catch {
      if (this.closed) return
      if (signal.aborted) this.store.recover(id,claim.token)
      else this.store.finish(id,claim.token,'unavailable',Date.now(),'Worker could not start. Check the CLI installation and repository, then resume.')
    }
  }

  /** Runs the task's verification command on the checkpoint. A failed gate sends the task back to the worker; a gate that could not run pauses the mission. */
  private async gate(id:string,token:string,repo:string,sha:string,command:string,signal:AbortSignal) {
    this.store.verification(id,token,'pending','')
    const verdict = await this.verify({repo,sha,command,rootDir:this.rootDir,signal})
    if (this.closed || signal.aborted) return null
    this.store.verification(id,token,verdict.status,verdict.output)
    if (verdict.status === 'passed') return {outcome:'passed' as const,summary:'Checkpoint saved. Verification command passed. Awaiting independent review.'}
    if (verdict.status === 'failed') return {outcome:'failed' as const,summary:'Verification command failed. The worker will see the output on its next attempt.'}
    return {outcome:'unavailable' as const,summary:'Verification could not run. Check the project, then resume.'}
  }
}
