import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { test, expect } from '@playwright/test'
import { createSandbox, launchApp, closeApp } from './helpers'

test('Missions saves an offline plan without authorizing execution', async () => {
  const sandbox = createSandbox()
  const git = (...args:string[]) => execFileSync('git',args,{cwd:sandbox.projectFolder,windowsHide:true})
  git('init','-q')
  writeFileSync(join(sandbox.projectFolder,'readme.md'),'Offline')
  git('add','readme.md')
  git('-c','user.name=Fixture','-c','user.email=test@example.org','commit','-qm','base')
  const {app,page} = await launchApp(sandbox)
  try {
    await page.locator('#missions-button').click()
    const view = page.locator('.missions')
    const press = (name:string) => view.getByRole('button',{name,exact:true}).click()
    await view.getByLabel('Goal or plan').fill('Update readme.md')
    await press('Choose repositories')
    await view.getByLabel('Smoke',{exact:true}).check()
    await press('Analyze')
    await press('Edit milestones')
    await view.getByLabel('Acceptance tests').fill('Confirm heading')
    await press('Configure workers')
    await expect(view.getByRole('heading',{name:'Does the work',level:3})).toBeVisible()
    await expect(view.getByRole('heading',{name:'Reviews it',level:3})).toBeVisible()
    for (const name of ['Claude implementer','Claude reviewer','Codex implementer','Codex reviewer']) {
      await expect(view.getByLabel(new RegExp('^'+name))).toBeVisible()
    }
    await view.getByLabel(/^Claude reviewer/).uncheck()
    await press('Review plan')
    await expect(view.getByRole('alert')).toContainText('at least two')
    await view.getByLabel(/^Claude reviewer/).check()
    await press('Review plan')
    await press('Save draft')
    await expect(view.getByRole('heading',{name:'Update readme.md',level:2,exact:true})).toBeVisible()
    await expect(view).toContainText('draft')
    await expect(view).toContainText('Confirm heading')
    await press('Approve and start')
    await page.getByRole('alertdialog').getByRole('button',{name:'Cancel'}).click()
    await expect(view).toContainText('draft')
    await press('Edit plan')
    await press('Analyze')
    await press('Edit milestones')
    await expect(view.getByLabel('Acceptance tests')).toHaveValue('Confirm heading')
    await press('Cancel')
    await press('New mission')
    await view.getByLabel('Markdown, text or PDF').setInputFiles({
      name:'plan.md', mimeType:'text/markdown', buffer:Buffer.from('# Docs\n- Update readme.md')
    })
    await expect(view.getByLabel('Goal or plan')).toHaveValue('# Docs\n- Update readme.md')
  } finally { await closeApp(app) }
})
