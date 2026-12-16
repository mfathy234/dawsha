import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { test, expect } from '@playwright/test'
import { createSandbox, launchApp, closeApp } from './helpers'

const RUST_PILOT = `# Rust port pilot
- Append a section titled Native terminal baseline to docs/terminal-core-plan.md without changing existing text. Add exactly three unchecked Markdown checklist items for measuring idle memory after 60 seconds, peak memory with nine streaming panes, and the Windows installer size in MiB. Leave all results unmeasured.

## Recovery check
- In docs/terminal-core-plan.md append one unchecked checklist item under the existing Native terminal baseline section for restarting the window and verifying that the same shell process survives without duplicating input. Preserve all three existing baseline items and all earlier text. Do not claim any test has run.`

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
    await expect(view).toContainText('Draft')
    await expect(view).toContainText('Confirm heading')
    await press('Approve and start')
    await page.getByRole('alertdialog').getByRole('button',{name:'Cancel'}).click()
    await expect(view).toContainText('Draft')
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
    await expect(view.getByRole('status')).toContainText('Imported plan.md · 1 task · 1 acceptance check')
  } finally { await closeApp(app) }
})

test('Missions imports the Rust pilot with task order, instructions and owned path intact', async () => {
  const sandbox = createSandbox()
  const git = (...args:string[]) => execFileSync('git',args,{cwd:sandbox.projectFolder,windowsHide:true})
  git('init','-q')
  mkdirSync(join(sandbox.projectFolder,'docs'),{recursive:true})
  writeFileSync(join(sandbox.projectFolder,'docs','terminal-core-plan.md'),'# Terminal plan\n\nExisting introduction.\n')
  git('add','docs/terminal-core-plan.md')
  git('-c','user.name=Fixture','-c','user.email=test@example.org','commit','-qm','base')
  const {app,page} = await launchApp(sandbox)
  try {
    await page.locator('#missions-button').click()
    const view = page.locator('.missions')
    const press = (name:string) => view.getByRole('button',{name,exact:true}).click()
    await view.getByLabel('Goal or plan').fill(RUST_PILOT)
    await press('Choose repositories')
    await view.getByLabel('Smoke',{exact:true}).check()
    await press('Analyze')
    await press('Edit milestones')

    await expect(view.locator('.mission-tasks button')).toHaveCount(2)
    const description = view.getByLabel('Task description')
    const owned = view.getByLabel('Owned files')
    const depends = view.getByLabel('Depends on task IDs')
    await expect(description).toHaveValue(RUST_PILOT.split('\n')[1].slice(2))
    await expect(description).toHaveValue(/without changing existing text/)
    await expect(description).toHaveValue(/Leave all results unmeasured/)
    await expect(owned).toHaveValue('docs/terminal-core-plan.md')
    await expect(depends).toHaveValue('')

    await view.locator('.mission-tasks button').nth(1).click()
    await expect(description).toHaveValue('In docs/terminal-core-plan.md append one unchecked checklist item under the existing Native terminal baseline section for restarting the window and verifying that the same shell process survives without duplicating input. Preserve all three existing baseline items and all earlier text. Do not claim any test has run.')
    await expect(description).toHaveValue(/Preserve all three existing baseline items and all earlier text/)
    await expect(description).toHaveValue(/Do not claim any test has run/)
    await expect(owned).toHaveValue('docs/terminal-core-plan.md')
    await expect(depends).toHaveValue('t1')
  } finally { await closeApp(app) }
})

test('Missions reads the native Rust port plan as milestones with details, at 1024 and 1440 wide', async () => {
  const sandbox = createSandbox()
  const git = (...args:string[]) => execFileSync('git',args,{cwd:sandbox.projectFolder,windowsHide:true})
  git('init','-q')
  writeFileSync(join(sandbox.projectFolder,'readme.md'),'Offline')
  git('add','readme.md')
  git('-c','user.name=Fixture','-c','user.email=test@example.org','commit','-qm','base')
  const plan = readFileSync('tests/fixtures/missions/native-rust-port.md','utf8') + '\n## Files\n\n- `readme.md`\n'
  const {app,page} = await launchApp(sandbox)
  try {
    await page.locator('#missions-button').click()
    const view = page.locator('.missions')
    const press = (name:string) => view.getByRole('button',{name,exact:true}).click()
    await view.getByLabel('Goal or plan').fill(plan)
    await press('Choose repositories')
    await view.getByLabel('Smoke',{exact:true}).check()
    await press('Analyze')
    await press('Edit milestones')
    await press('Configure workers')
    await press('Review plan')
    await press('Save draft')
    await expect(view.getByRole('heading',{name:'Dawsha in native Rust',level:2})).toBeVisible()

    const rows = view.locator('.mission-task')
    await expect(rows).toHaveCount(20)
    expect(await view.locator('.mission-milestone').count()).toBeGreaterThanOrEqual(4)
    await expect(view.locator('.mission-seg')).toHaveCount(await view.locator('.mission-milestone').count())
    await expect(view.locator('.mission-callout')).toContainText('Waiting for your approval')
    await expect(view.getByText('No prerequisites').first()).toBeVisible()
    await expect(view.getByText(/^After t\d+/).first()).toBeVisible()

    await rows.nth(5).click()
    const details = view.locator('.mission-details')
    await expect(details.locator('h3')).toHaveText((await rows.nth(5).locator('.mission-task-title').innerText()).trim())
    await expect(details).toContainText('Acceptance tests')
    await expect(rows.nth(5)).toHaveAttribute('aria-pressed','true')

    for (const width of [1024,1440]) {
      await app.evaluate(({BrowserWindow},w) => { BrowserWindow.getAllWindows()[0].setSize(w,728) }, width)
      await expect.poll(() => page.evaluate(() => window.innerWidth)).toBeGreaterThan(width - 40)
      const clipped = await page.evaluate(() => {
        const root = document.querySelector('.mission-board')!
        const over = root.scrollWidth > root.clientWidth + 1
        const titles = [...document.querySelectorAll<HTMLElement>('.mission-task-title')]
        return { over, cut: titles.filter(t => t.scrollHeight > t.clientHeight + 1 || getComputedStyle(t).textOverflow === 'ellipsis').length }
      })
      expect(clipped).toEqual({ over: false, cut: 0 })
    }
  } finally { await closeApp(app) }
})
