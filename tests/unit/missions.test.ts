import { describe, expect, it } from 'vitest'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { impacted, validatePlan, type Plan } from '../../src/shared/missions'
import { MissionStore } from '../../src/main/missions/store'

const task = (id: string, path: string, needs: string[] = []) => ({
  id, title: id, milestone: 'Core', repo: '/repo', paths: [path], needs,
  tests: ['unit'], minutes: 30, quota: 10
})
const plan: Plan = {
  title: 'Demo', constraints: 'Offline', tasks: [task('a','src'), task('b','SRC/lib'), task('c','tests',['a'])],
  workers: [{id:'one', provider:'claude'}, {id:'two', provider:'claude'}],
  reserve: 20, retries: 1, parallel: 2, autonomy: 'continuous'
}
const limits = (percent = 10, at = 100) => ({ claude: { at, windows: [
  {key:'week', label:'Weekly', percent, resetsAt: 5000000},
  {key:'hour', label:'Hourly', percent: 10, resetsAt: 5000000}
] } })
describe('mission planning', () => {
  it('rejects duplicate paths even when the case differs',()=>{
    const duplicate = {...task('a','t'),paths:['a.TS','a.ts']}
    expect(()=>validatePlan({...plan,tasks:[duplicate]})).toThrow()
  })
  it('rejects a plan whose serialized size is past the cap',()=>{
    expect(()=>validatePlan({...plan,constraints:'x'.repeat(16_000),tasks:Array.from({length:60},(_,i)=>({...task('t'+i,'p'+i),title:'y'.repeat(15_000),tests:Array.from({length:50},()=>'z'.repeat(15_000))}))})).toThrow('too large')
  })
  it('rejects cycles and unsafe paths', () => {
    expect(() => validatePlan({...plan,tasks:[task('a','a',['b']),task('b','b',['a'])]})).toThrow()
    for (const path of ['../x','a/../x','C:/x','.git/config','.env','a\\b','/tmp','x/.env.local']) {
      expect(() => validatePlan({...plan,tasks:[task('a',path)]})).toThrow()
    }
  })
  it('invalidates downstream work only', () => {
    expect(impacted(plan.tasks,['a'])).toEqual(['a','c'])
  })
})
describe('transactional dispatch', () => {
  it('finishes a reapproved plan with no outstanding work and retains review evidence across edits',()=>{
    const s = new MissionStore(':memory:')
    const one = {...plan,tasks:plan.tasks.slice(0,1)}
    const id = s.create(one)
    s.approve(id,0)
    const a = s.claim(id,limits(),100)!
    s.checkpoint(id,a.token,'a'.repeat(40))
    s.finish(id,a.token,'passed',100)
    s.pause(id)
    s.replan(id,s.read(id).revision,{...one,reserve:25})
    expect(s.list()[0].tasks[0]).toMatchObject({state:'review',checkpoint:'a'.repeat(40)})
    s.approve(id,s.read(id).revision)
    const review = s.claim(id,limits(),101)!
    expect(review.worker.id).not.toBe(a.worker.id)
    s.finish(id,review.token,'passed',102)
    s.replan(id,s.read(id).revision,one)
    s.approve(id,s.read(id).revision)
    expect(s.read(id).status).toBe('complete')
    s.close()
  })
  it('preserves failed reviews on replan and retains feedback across handoff and quota exhaustion',()=>{
    const s = new MissionStore(':memory:')
    const one = {...plan,tasks:plan.tasks.slice(0,1),retries:0}
    const id = s.create(one)
    s.approve(id,0)
    const a = s.claim(id,limits(),100)!
    s.checkpoint(id,a.token,'a'.repeat(40))
    s.finish(id,a.token,'passed',100)
    s.finish(id,s.claim(id,limits(),101)!.token,'failed',102,'Missing validation')
    s.replan(id,s.read(id).revision,one)
    s.approve(id,s.read(id).revision)
    expect(s.list()[0].tasks[0]).toMatchObject({state:'failed',checkpoint:'a'.repeat(40)})
    expect(s.read(id).status).toBe('paused')
    s.handoff(id,'a','two')
    s.resume(id)
    const handoff = s.claim(id,limits(),103)!
    expect(handoff.worker.id).toBe('two')
    s.finish(id,handoff.token,'quota',104,'Quota exhausted')
    expect(s.read(id).progress[0]).toMatchObject({feedback:'Missing validation'})
    s.close()
  })
  it('requires consent to switch, records quota exhaustion and keeps the checkpoint', () => {
    const s = new MissionStore(':memory:')
    const id = s.create({...plan,workers:[plan.workers[0],{id:'other',provider:'codex'}]})
    s.approve(id,0)
    const codex = {codex:limits().claude}
    expect(s.claim(id,codex,100)).toBeNull()
    const a = s.claim(id,limits(),100)!
    s.checkpoint(id,a.token,'a'.repeat(40))
    s.finish(id,a.token,'quota',101)
    expect(s.claim(id,{...limits(),...codex},102)).toBeNull()
    s.handoff(id,'a','other')
    expect(s.claim(id,codex,102)?.worker.provider).toBe('codex')
    expect(s.list()[0].tasks[0].checkpoint).toBe('a'.repeat(40))
    s.close()
  })
  it('uses an approved alternative worker for implementation and independent review', () => {
    const s = new MissionStore(':memory:')
    const id = s.create({...plan,allowSwitch:true,workers:[plan.workers[0],{id:'other',provider:'codex'}]})
    s.approve(id,0)
    const a = s.claim(id,{codex:limits().claude},100)!
    expect(a.worker.id).toBe('other')
    s.finish(id,a.token,'passed',101)
    const review = s.claim(id,limits(),102)!
    expect(review.phase).toBe('review')
    expect(review.worker.id).toBe('one')
    s.close()
  })
  it('invalidates only changed tasks and descendants, requires reapproval, rejects old revisions', () => {
    const s = new MissionStore(':memory:')
    const id = s.create(plan)
    s.approve(id,0)
    for (let i=0;i<4;i++) s.finish(id,s.claim(id,limits(),100)!.token,'passed',101)
    s.pause(id)
    const rev = s.read(id).revision
    const next = {...plan,tasks:[task('a','changed'),...plan.tasks.slice(1)]}
    s.replan(id,rev,next)
    expect(s.read(id).status).toBe('draft')
    expect(s.list()[0].tasks.map(t=>t.state)).toEqual(['queued','done','queued'])
    expect(()=>s.replan(id,rev,next)).toThrow()
    s.close()
  })
  it('keeps ownership across connections and restart until explicit recovery', () => {
    const dir = mkdtempSync(join(tmpdir(),'dawsha-missions-'))
    const path = join(dir,'private.sqlite')
    const first = new MissionStore(path)
    const id = first.create(plan)
    first.approve(id,0)
    const second = new MissionStore(path)
    const original = first.claim(id,limits(),100)!
    expect(second.claim(id,limits(),100)).toBeNull()
    first.close()
    second.close()
    const reopened = new MissionStore(path)
    try {
      expect(reopened.claim(id,limits(),100)).toBeNull()
      reopened.pause(id)
      reopened.checkpoint(id,original.token,'abc1234'.padEnd(40,'0'))
      expect(reopened.checkpoints(id)).toHaveLength(1)
      reopened.recover(id,original.token,105)
      expect(() => reopened.finish(id,original.token,'passed')).toThrow()
      expect(reopened.claim(id,limits(10,110),110)).toBeNull()
      reopened.resume(id)
      const retry = reopened.claim(id,limits(10,110),110)!
      expect(retry.token).not.toBe(original.token)
      reopened.finish(id,retry.token,'failed',120)
      expect(reopened.read(id).progress[0].state).toBe('failed')
      expect(reopened.read(id).status).toBe('paused')
    } finally {
      reopened.close()
      rmSync(dir,{recursive:true,force:true})
    }
  })
  it('requires approval, locks overlapping paths and gates downstream work on independent review', () => {
    const store = new MissionStore(':memory:')
    const id = store.create(plan)
    expect(store.claim(id, limits(),100)).toBeNull()
    store.approve(id,0)
    const a = store.claim(id, limits(),100)!
    expect(a.task.id).toBe('a')
    expect(store.claim(id, limits(),100)).toBeNull()
    store.finish(id,a.token,'passed')
    expect(() => store.finish(id,a.token,'passed')).toThrow()
    const review = store.claim(id,limits(10,110),110)!
    expect(review.phase).toBe('review')
    expect(review.worker.id).not.toBe(a.worker.id)
    store.finish(id,review.token,'passed')
    expect(store.claim(id,limits(10,120),120)?.task.id).toBe('b')
    expect(store.claim(id,limits(10,120),120)?.task.id).toBe('c')
    store.close()
  })
  it('blocks unknown, stale or insufficient quota and shares reservations across missions', () => {
    const store = new MissionStore(':memory:')
    const first = store.create(plan)
    const second = store.create({...plan,tasks:[task('d','docs')]})
    store.approve(first,0)
    store.approve(second,0)
    expect(store.claim(first,{},100)).toBeNull()
    expect(store.claim(first,limits(),2000000)).toBeNull()
    expect(store.claim(first,limits(71),100)).toBeNull()
    expect(store.claim(first,limits(70),100)).toBeTruthy()
    expect(store.claim(second,limits(70),100)).toBeNull()
    store.close()
  })
})
