import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { BUILTIN_MEMBERS } from '../../src/shared/crewBuiltins'
import type { MissionView, Plan } from '../../src/shared/missions'

const handlers = new Map<string,(...args:unknown[])=>unknown>()
const dir = mkdtempSync(join(tmpdir(),'dawsha-mission-ipc-'))
let close: ()=>void
vi.mock('electron',()=>({
  app:{getPath:()=>dir,once:(_event:string,handler:()=>void)=>{close=handler}},
  ipcMain:{handle:(name:string,handler:(...args:unknown[])=>unknown)=>handlers.set(name,handler)}
}))
vi.mock('../../src/main/missions/runner',()=>({runMissionTask:vi.fn()}))
vi.mock('../../src/main/missions/inventory',()=>({readInventory:async()=>({root:dir,head:'b'.repeat(40),files:['a.ts']})}))

it('allows only the main frame to plan against current, in-scope projects and pins the approved Crew model',async()=>{
  const {registerMissions} = await import('../../src/main/missions/ipc')
  const webContents = {mainFrame:{}}
  const event = {sender:webContents,senderFrame:webContents.mainFrame}
  const member = {...BUILTIN_MEMBERS.find(m=>m.id==='omar')!,id:'custom',projects:['Allowed']}
  const settings = {crew:{hidden:[],members:[member]},projects:[{folder:dir,name:'Other',id:'p'}]}
  registerMissions(()=>({webContents,isDestroyed:()=>false}) as never,()=>settings as never,async()=>({claude:null,codex:null}))
  const plan:Plan = {
    title:'Demo',constraints:'Offline',parallel:1,autonomy:'step',reserve:10,retries:0,
    bases:{[dir]:'b'.repeat(40)},workers:[{id:'custom',provider:'claude',model:'opus'},{id:'sami',provider:'claude'}],
    tasks:[{id:'a',title:'Inspect',repo:dir,paths:['a.ts'],tests:['Inspect'],needs:[],milestone:'One',quota:5,minutes:10}]
  }
  const list = handlers.get('missions:list')!
  const save = handlers.get('missions:save')!
  const command = handlers.get('missions:command')!
  try {
    for (const bad of [{...event,sender:{}},{...event,senderFrame:{}}]) {
      expect(()=>list(bad)).toThrow()
      expect(()=>command(bad)).toThrow()
      await expect(save(bad,plan,['p'])).rejects.toThrow()
      await expect(handlers.get('missions:inspect')!(bad,['p'])).rejects.toThrow()
    }
    await expect(save(event,plan,['p'])).rejects.toThrow(/access/)
    settings.projects[0].name = 'Allowed'
    await expect(save(event,{...plan,bases:{}},['p'])).rejects.toThrow(/changed/)
    const id = await save(event,plan,['p'])
    const [m] = list(event) as MissionView[]
    expect(m.id).toBe(id)
    expect(m.status).toBe('draft')
    expect(m.plan.workers[0].model).toBe('sonnet')
    expect(()=>command(event,id,0,'delete')).toThrow(/Unknown/)
  } finally {
    close()
    rmSync(dir,{recursive:true,force:true})
  }
})
