import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const PARENT = '019a0000-0000-7000-8000-000000000001'
const WORKER = '019a0000-0000-7000-8000-000000000002'

const jsonl = (...records: object[]): string => records.map((record) => JSON.stringify(record)).join('\n') + '\n'

test('Codex sub-agents appear in Helpers and chat background, then finish', async () => {
  const sandbox = createSandbox()
  const now = new Date()
  const parentAt = new Date(now.getTime() - 5000)
  const iso = (value: Date): string => value.toISOString()
  const fileStamp = (value: Date): string => value.toISOString().slice(0,19).replace(/:/g,'-')
  const datePath = join(String(now.getUTCFullYear()),String(now.getUTCMonth()+1).padStart(2,'0'),String(now.getUTCDate()).padStart(2,'0'))
  const dir = join(sandbox.codexHome,'sessions',datePath)
  mkdirSync(dir,{recursive:true})
  const parentPath = join(dir,`rollout-${fileStamp(parentAt)}-${PARENT}.jsonl`)
  const workerPath = join(dir,`rollout-${fileStamp(now)}-${WORKER}.jsonl`)
  const launchedAt = iso(parentAt)
  writeFileSync(parentPath,jsonl(
    {type:'session_meta',payload:{id:PARENT,cwd:sandbox.projectFolder,timestamp:launchedAt,source:'cli'}},
    {type:'event_msg',timestamp:launchedAt,payload:{type:'user_message',message:'Review the release notes'}},
    {type:'response_item',timestamp:launchedAt,payload:{type:'function_call',name:'spawn_agent',call_id:'spawn-release',arguments:JSON.stringify({task_name:'release',agent_type:'worker',message:'Review release notes'})}},
    {type:'response_item',timestamp:launchedAt,payload:{type:'function_call_output',call_id:'spawn-release',output:JSON.stringify({task_name:'/root/release'})}}
  ),'utf8')
  writeFileSync(workerPath,jsonl(
    {type:'session_meta',payload:{id:WORKER,cwd:sandbox.projectFolder,timestamp:iso(now),source:{subagent:{thread_spawn:{parent_thread_id:PARENT,depth:1,agent_path:'/root/release',agent_role:'worker'}}}}},
    {type:'event_msg',timestamp:iso(now),payload:{type:'task_started'}},
    {type:'response_item',timestamp:iso(now),payload:{type:'function_call',name:'exec_command',arguments:JSON.stringify({cmd:'inspect release notes'})}}
  ),'utf8')
  writeFileSync(join(sandbox.codexHome,'session_index.jsonl'),JSON.stringify({id:PARENT,thread_name:'Review release notes'})+'\n','utf8')

  const {app,page} = await launchApp(sandbox)
  try {
    await page.keyboard.press('Control+Shift+R')
    await page.locator('.rp-row',{hasText:'Review release notes'}).click()
    await expect(page.locator('.pane')).toHaveCount(1)
    const pane = page.locator('.pane').first()
    await pane.getByRole('group',{name:'Session view'}).getByRole('button',{name:'Chat',exact:true}).click()

    const background = pane.locator('.chat-bg')
    await expect(background).toBeVisible({timeout:35000})
    await background.locator('.chat-bg-head').click()
    const backgroundWorker = background.locator('.chat-bg-row')
    await expect(backgroundWorker).toHaveCount(1)
    await expect(backgroundWorker).toContainText('/root/release')
    await expect(backgroundWorker).toHaveAttribute('data-status','running')

    await page.keyboard.press('Control+Alt+i')
    const panel = page.locator('.side-panel')
    await expect(panel.getByRole('tab',{name:/In this chat/})).toHaveAttribute('aria-selected','true')
    const helpers = panel.locator('[data-inv-card="helpers"] .inv-helper')
    await expect(helpers).toHaveCount(1,{timeout:35000})
    await expect(helpers.first()).toContainText('/root/release')
    await expect(helpers.first()).toHaveClass(/running/)

    appendFileSync(workerPath,jsonl({type:'event_msg',timestamp:iso(new Date()),payload:{type:'task_complete',last_agent_message:'Review complete'}}),'utf8')
    await expect(backgroundWorker).toHaveAttribute('data-status','done',{timeout:35000})
    await expect(helpers.first()).toHaveClass(/done/,{timeout:35000})
    await backgroundWorker.click()
    await expect(pane.locator('.chat-card',{hasText:'Review complete'})).toBeVisible()
  } finally { await closeApp(app) }
})
