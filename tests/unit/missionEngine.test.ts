import { describe, expect, it, vi } from 'vitest'
import { MissionStore } from '../../src/main/missions/store'
import { MissionEngine } from '../../src/main/missions/engine'
import type { Plan } from '../../src/shared/missions'

const plan: Plan = {
  title:'Offline', constraints:'No tools', tasks:[{
    id:'a',title:'Update file',milestone:'One',repo:'/repo',paths:['a.ts'],needs:[],tests:['Inspect diff'],minutes:1,quota:1
  }],workers:[{id:'one',provider:'claude'},{id:'two',provider:'claude'}],bases:{'/repo':'b'.repeat(40)},
  reserve:10,retries:0,parallel:1,autonomy:'continuous'
}
const limits = async () => ({claude:{at:Date.now(),windows:[{key:'week',label:'Week',percent:1,resetsAt:null}]}})
const authorized = () => ({instructions:'Do work',model:''})

describe('mission engine',()=>{
  it('passes same-repository ancestors through cross-repository dependencies and supplies rejected review feedback',async()=>{
    const store = new MissionStore(':memory:')
    const task = plan.tasks[0]
    const id = store.create({...plan,bases:{...plan.bases,'/other':'c'.repeat(40)},retries:1,tasks:[
      task,{...task,id:'b',repo:'/other',needs:['a']},{...task,id:'c',needs:['b']}
    ]})
    const seen:unknown[] = []
    const engine = new MissionEngine(store,'/tmp',limits,authorized,async job=>{
      seen.push(job)
      if (seen.length===6) return {outcome:'failed',summary:'Missing heading'}
      return {outcome:'passed',sha:job.task.id.repeat(40),summary:'Accepted'}
    })
    try {
      engine.command(id,0,'approve')
      await vi.waitFor(()=>expect(engine.list()[0].status).toBe('complete'))
      expect(seen[4]).toMatchObject({dependencies:['a'.repeat(40)]})
      expect(seen[6]).toMatchObject({checkpoint:'c'.repeat(40),feedback:'Missing heading'})
    } finally { engine.close() }
  })
  it('stops only the selected worker and allows other claims to drain',async()=>{
    const store = new MissionStore(':memory:')
    const id = store.create({...plan,parallel:2,tasks:[plan.tasks[0],{...plan.tasks[0],id:'b',paths:['b.ts']}]})
    const signals = new Map<string,AbortSignal>()
    let finish!:()=>void
    const pending = new Promise<void>(resolve=>{finish=resolve})
    const engine = new MissionEngine(store,'/tmp',limits,authorized,async job=>{
      signals.set(job.task.id,job.signal)
      await pending
      return {outcome:'passed',sha:'d'.repeat(40),summary:'Done'}
    })
    try {
      engine.command(id,0,'approve')
      await vi.waitFor(()=>expect(signals.size).toBe(2))
      engine.command(id,store.read(id).revision,'cancel','b')
      expect(signals.get('b')?.aborted).toBe(true)
      expect(signals.get('a')?.aborted).toBe(false)
      finish()
      await vi.waitFor(()=>expect(engine.list()[0].tasks[0].state).toBe('review'))
    } finally { finish(); engine.close() }
  })
  it('cannot resume a cancelled claim while the provider is still exiting',async()=>{
    const store = new MissionStore(':memory:')
    const id = store.create(plan)
    let finish!:()=>void
    const pending = new Promise<void>(resolve=>{finish=resolve})
    const engine = new MissionEngine(store,'/tmp',limits,authorized,async()=>{
      await pending
      return {outcome:'passed',sha:'c'.repeat(40),summary:'Late'}
    })
    try {
      engine.command(id,0,'approve')
      await vi.waitFor(()=>expect(engine.list()[0].tasks[0].active).toBe(true))
      engine.command(id,store.read(id).revision,'cancel')
      expect(()=>engine.command(id,store.read(id).revision,'resume')).toThrow()
      finish()
      await vi.waitFor(()=>expect(engine.list()[0].tasks[0].active).toBe(false))
      expect(engine.list()[0].tasks[0].checkpoint).toBeUndefined()
    } finally { finish(); engine.close() }
  })
  it('executes after approval, passes the checkpoint to a distinct reviewer and rejects stale commands',async()=>{
    const store = new MissionStore(':memory:')
    const id = store.create(plan)
    const sha = 'a'.repeat(40)
    const run = vi.fn(async (_input:unknown)=>({outcome:'passed' as const,summary:'ok',sha}))
    const engine = new MissionEngine(store,'/tmp',limits,authorized,run)
    try {
      expect(run).not.toHaveBeenCalled()
      engine.command(id,0,'approve')
      expect(()=>engine.command(id,0,'pause')).toThrow()
      await vi.waitFor(()=>expect(engine.list()[0].status).toBe('complete'))
      expect(run).toHaveBeenCalledTimes(2)
      expect(run.mock.calls[1][0]).toMatchObject({checkpoint:sha,phase:'review',worker:{id:'two'}})
    } finally { engine.close() }
  })
  it('holds a crashed worker until recovery and never launches a revoked worker',async()=>{
    const store = new MissionStore(':memory:')
    const id = store.create(plan)
    store.approve(id,0)
    store.claim(id,await limits())
    const run = vi.fn()
    const engine = new MissionEngine(store,'/tmp',limits,()=>null,run)
    try {
      const orphan = engine.list()[0]
      expect(orphan.status).toBe('paused')
      expect(orphan.tasks[0].orphaned).toBe(true)
      engine.command(id,orphan.revision,'recover','a')
      engine.command(id,store.read(id).revision,'retry','a')
      engine.command(id,store.read(id).revision,'resume')
      await vi.waitFor(()=>expect(engine.list()[0].waiting).toBeTruthy())
      expect(run).not.toHaveBeenCalled()
    } finally { engine.close() }
  })
})
