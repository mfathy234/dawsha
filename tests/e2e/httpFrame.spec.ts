import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const readSettings = (userData: string): Record<string, unknown> => JSON.parse(readFileSync(join(userData, 'settings.json'), 'utf8'))

async function openFake(page: Page): Promise<void> {
  await page.evaluate(() => window.localStorage.setItem('dawsha.http.fake', '1'))
  await page.reload()
  await page.waitForSelector('html[data-ready="true"]', { timeout: 30_000 })
}

for (const size of [{ width: 2400, height: 1350 }, { width: 1024, height: 728 }]) {
  test(`the HTTP view stays inside the window in the Sidebar frame at ${size.width} wide`, async () => {
    const sandbox = createSandbox()
    writeFileSync(join(sandbox.userData, 'settings.json'), JSON.stringify({ ...readSettings(sandbox.userData), appearance: { panes: 'quiet', frame: 'sidebar', tone: 'warm' } }), 'utf8')
    const { app, page } = await launchApp(sandbox)
    try {
      await app.evaluate(({ BrowserWindow }, bounds) => { const window = BrowserWindow.getAllWindows()[0]; window.setBounds({ x: 0, y: 0, ...bounds }) }, size)
      await openFake(page)
      const collapse = page.locator('#sidebar-collapse')
      if (await collapse.isVisible()) await collapse.click()
      await page.locator('#rail-views').click()
      await page.getByRole('menuitem', { name: /^HTTP/ }).click()
      const view = page.locator('#http-view')
      await expect(view).toBeVisible()
      await expect(page.locator('.hx-tree .hx-node').first()).toBeVisible()
      await page.locator('#hx-name').click()
      await page.getByRole('dialog').locator('input').fill('A request with a very long name '.repeat(12))
      await page.keyboard.press('Enter')
      await page.locator('#hx-send').click()
      await page.waitForTimeout(600)
      await page.locator('[aria-label="Response beside"]').click()
      await page.locator('[aria-label="Response beside"]').click()
      const spill = await page.evaluate(() => [...document.querySelectorAll('#http-view *')].filter(el => { const r = el.getBoundingClientRect(); return r.width > 0 && r.right > window.innerWidth + 0.5 }).slice(0, 8).map(el => `${el.tagName}.${(el as HTMLElement).className}:${Math.round(el.getBoundingClientRect().right)}`))
      console.log('SPILL', JSON.stringify(spill))
      const geometry = await page.evaluate(() => {
        const rect = (selector: string): { right: number; left: number } | null => { const el = document.querySelector(selector); if (!el) return null; const r = el.getBoundingClientRect(); return { left: Math.round(r.left), right: Math.round(r.right) } }
        return { window: window.innerWidth, view: rect('#http-view'), work: rect('.hx-work'), save: rect('[aria-label="Save request"]'), env: rect('#hx-env'), send: rect('#hx-send') }
      })
      console.log(JSON.stringify(geometry))
      expect(geometry.view!.right).toBeLessThanOrEqual(geometry.window)
      for (const key of ['save', 'env', 'send'] as const) expect(geometry[key]!.right, key).toBeLessThanOrEqual(geometry.window)
    } finally { await closeApp(app) }
  })
}
