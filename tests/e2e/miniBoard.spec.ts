import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { bufferText, closeApp, createSandbox, feedTerminal, launchApp } from './helpers'

const readSettings = (dir: string): any => JSON.parse(readFileSync(join(dir, 'settings.json'), 'utf8'))
const PERMISSION = '● Bash(npm test)\r\nDo you want to proceed?\r\n1. Yes\r\n3. No\r\n'

async function openMini(app: ElectronApplication, page: Page): Promise<Page> {
  const opened = app.waitForEvent('window')
  await page.getByRole('button', { name: 'View', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Mini window' }).click()
  const mini = await opened
  await expect(mini.locator('#mini')).toBeVisible()
  return mini
}

test('the Mini window groups sessions, folds Idle, shows Pip and a compact mode, and remembers all of it', async () => {
  const sandbox = createSandbox({ settings: { companion: { enabled: true, introSeen: true, defaultedOn: true } } })
  let session = await launchApp(sandbox)
  try {
    const add = session.page.getByRole('button', { name: 'New Claude session in Smoke', exact: true })
    await add.click()
    await add.click()
    await expect(session.page.locator('.pane')).toHaveCount(2)
    const termId = (await session.page.locator('.pane').first().locator('.term-host.active').getAttribute('data-term-id'))!
    const mini = await openMini(session.app, session.page)
    // With nothing that needs you or works, the idle sessions are simply listed.
    await expect(mini.locator('.mini-card')).toHaveCount(2)
    await expect(mini.locator('.mini-pipbar')).toContainText('All quiet.')
    await expect.poll(async () => (await bufferText(session.page, termId)).replace(/\n/g, '').trimEnd()).toMatch(/[>$#%]$/)
    await expect(async () => {
      await feedTerminal(session.page, termId, PERMISSION)
      await expect(mini.locator('.mini-card[data-state="needs"]')).toHaveCount(1, { timeout: 1500 })
    }).toPass({ timeout: 20_000 })
    await expect(mini.locator('.mini-card')).toHaveCount(1)
    await expect(mini.locator('.mini-group[data-group="needs"]')).toContainText('Needs you')
    await expect(mini.locator('.mini-pipbar')).toContainText('needs you.')
    await expect(mini.locator('.mini-pipbar .mini-pip')).toHaveAttribute('data-mood', 'waiting')
    await expect(mini.locator('.mini-card[data-state="needs"]').getByRole('button', { name: 'Allow', exact: true })).toBeVisible()
    await expect(mini.getByRole('button', { name: 'Show 1 idle session' })).toHaveAttribute('aria-expanded', 'false')
    await mini.getByRole('button', { name: 'Show 1 idle session' }).click()
    await expect(mini.locator('.mini-card')).toHaveCount(2)
    await expect.poll(() => readSettings(sandbox.userData).miniWindow?.idleOpen).toBe(true)

    await mini.getByRole('button', { name: 'Window options' }).click()
    await mini.getByRole('menuitemcheckbox', { name: 'Compact view' }).click()
    await expect(mini.locator('.mini-compact')).toHaveCount(1)
    await expect(mini.locator('.mini-pipbar')).toHaveCount(0)
    await expect(mini.locator('.mini-header .mini-tiny-pip')).toBeVisible()
    await expect(mini.locator('.mini-card .mini-line').first()).toBeHidden()
    await expect.poll(() => readSettings(sandbox.userData).miniWindow?.compact).toBe(true)
    const chip = await mini.locator('.mini-header .mini-chip').first().boundingBox()
    expect(chip?.height).toBe(20)
  } finally { await closeApp(session.app) }
  session = await launchApp(sandbox)
  try {
    const mini = await openMini(session.app, session.page)
    await expect(mini.locator('.mini-compact')).toHaveCount(1)
    await expect(mini.locator('.mini-card')).toHaveCount(2)
    expect(readSettings(sandbox.userData).miniWindow).toMatchObject({ compact: true, idleOpen: true })
  } finally { await closeApp(session.app) }
})

test('Pip is left out of the Mini window when the companion is off, and the window never outgrows 55% of the work area', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    const add = page.getByRole('button', { name: 'New Claude session in Smoke', exact: true })
    for (let n = 0; n < 10; n += 1) await add.click()
    const mini = await openMini(app, page)
    await expect(mini.locator('.mini-card')).toHaveCount(10)
    await expect(mini.locator('.mini-pipbar .mini-pip')).toBeHidden()
    const area = await app.evaluate(({ screen }) => screen.getPrimaryDisplay().workArea)
    const bounds = await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().find(w => w.getTitle() === 'Dawsha Mini')!.getBounds())
    expect(bounds.height).toBeLessThanOrEqual(Math.floor(area.height * 0.55))
    expect(bounds.width).toBeLessThanOrEqual(Math.max(300, Math.floor(area.width * 0.3)))
    await expect.poll(() => mini.locator('.mini-content').evaluate(el => el.scrollHeight > el.clientHeight)).toBe(true)
  } finally { await closeApp(app) }
})
