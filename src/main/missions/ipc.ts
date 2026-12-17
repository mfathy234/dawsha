import { app, ipcMain, type BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { existsSync, mkdirSync, realpathSync } from 'node:fs'
import { join } from 'node:path'
import { resolveWorkers, workerPreset } from '../../shared/missionWorkers'
import type { KnownLimits } from '../../shared/agentLimits'
import { screenText } from '../../shared/missionPlanning'
import { validatePlan, type MissionAction, type Plan } from '../../shared/missions'
import type { Settings } from '../../shared/types'
import { readInventory } from './inventory'
import { MissionStore } from './store'
import { MissionEngine } from './engine'
import { runMissionTask } from './runner'

export function registerMissions(window: () => BrowserWindow | null, settings: () => Settings, knownLimits:()=>Promise<KnownLimits>) {
  let store: MissionStore | undefined
  let engine: MissionEngine | undefined
  const dir = join(app.getPath('userData'),'missions')
  function authorize(event: IpcMainInvokeEvent) {
    const main = window()
    if (!main || main.isDestroyed() || event.sender !== main.webContents || event.senderFrame !== main.webContents.mainFrame) {
      throw new Error('Use the main Dawsha window.')
    }
  }
  function service() {
    if (!store || !engine) {
      mkdirSync(dir,{recursive:true,mode:0o700})
      store = new MissionStore(join(dir,'missions.sqlite'))
      engine = new MissionEngine(store,dir,async()=>{
        const {claude,codex,agy} = await knownLimits()
        return {claude:claude ?? undefined,codex:codex ?? undefined,agy:agy ?? undefined}
      },(worker,task,phase)=>{
        const preset = workerPreset(worker.id,worker.provider)
        if (!preset || (phase === 'work' && preset.role === 'review') || (worker.model ?? '') !== preset.model) return null
        const project = settings().projects.find(p => {
          try { return realpathSync(p.folder) === task.repo } catch { return false }
        })
        if (!project) return null
        return {instructions:preset.instructions,model:preset.model}
      },runMissionTask)
    }
    return {store,engine}
  }
  if (existsSync(join(dir,'missions.sqlite'))) service()
  app.once('will-quit',() => engine?.close())
  async function inspect(event: IpcMainInvokeEvent, ids: string[]) {
    authorize(event)
    if (!Array.isArray(ids) || !ids.length || ids.length > 10 || new Set(ids).size !== ids.length ||
        ids.some(id => typeof id !== 'string')) throw new Error('Choose one to ten projects.')
    const inventories = []
    for (const id of ids) inventories.push(await readInventory(settings().projects,id))
    return inventories
  }
  ipcMain.handle('missions:inspect',inspect)
  ipcMain.handle('missions:list',event => {
    authorize(event)
    return service().engine.list()
  })
  ipcMain.handle('missions:command',(event,id:string,revision:number,action:MissionAction,taskId?:string,workerId?:string)=>{
    authorize(event)
    if (typeof id !== 'string' || !Number.isSafeInteger(revision)) throw new Error('Invalid mission command.')
    service().engine.command(id,revision,action,taskId,workerId)
  })
  ipcMain.handle('missions:save',async (event,plan:Plan,ids:string[],existingId?:string,revision?:number) => {
    authorize(event)
    validatePlan(plan)
    screenText(JSON.stringify(plan))
    const repos = await inspect(event,ids)
    if (plan.tasks.some(t => !repos.some(repo => repo.root === t.repo && repo.head === plan.bases?.[repo.root]))) {
      throw new Error('Repository changed. Analyze again.')
    }
    authorize(event)
    plan = {...plan,workers:resolveWorkers(plan.workers,!!plan.allowSwitch)}
    const {store} = service()
    if (existingId !== undefined) {
      if (typeof existingId !== 'string' || revision === undefined) throw new Error('Missing mission revision.')
      store.replan(existingId,revision,plan)
      return existingId
    }
    return store.create(plan)
  })
  return { service }
}
