import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const readSettings = (userData: string): Record<string, unknown> => JSON.parse(readFileSync(join(userData, 'settings.json'), 'utf8'))

async function expectOneLineStatusBar(page: Page): Promise<void> {
  const bar = await page.evaluate(() => {
    const el = document.querySelector<HTMLElement>('.hx-statusbar')!
    const line = parseFloat(getComputedStyle(el).lineHeight) || 20
    const items = [...el.children].filter((child) => (child as HTMLElement).offsetWidth > 0).map((child) => ({ text: (child as HTMLElement).innerText, height: Math.round(child.getBoundingClientRect().height) }))
    return { line, height: Math.round(el.getBoundingClientRect().height), scroll: el.scrollHeight, client: el.clientHeight, items }
  })
  console.log('STATUSBAR', JSON.stringify(bar))
  expect(bar.height).toBeLessThanOrEqual(29)
  expect(bar.scroll).toBeLessThanOrEqual(bar.client)
  for (const item of bar.items) expect(item.height, item.text).toBeLessThan(bar.line * 1.5)
}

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
      await expectOneLineStatusBar(page)
    } finally { await closeApp(app) }
  })
}

test('History, Runner and Mocks keep usable room at 1024x728 in the Sidebar frame', async () => {
  const sandbox = createSandbox()
  writeFileSync(join(sandbox.userData, 'settings.json'), JSON.stringify({ ...readSettings(sandbox.userData), appearance: { panes: 'quiet', frame: 'sidebar', tone: 'warm' } }), 'utf8')
  const { app, page } = await launchApp(sandbox)
  try {
    await app.evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1024, height: 728 }) })
    await openFake(page)
    await page.locator('#http-button').click()
    await expect(page.locator('.hx-tree .hx-node').first()).toBeVisible()
    await page.locator('.hx-tree .hx-node', { hasText: 'List stock' }).click()
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toBeVisible()
    await page.waitForTimeout(400)
    const box = async (selector: string): Promise<{ left: number; right: number; width: number; height: number }> => {
      const found = await page.locator(selector).first().boundingBox()
      if (!found) throw new Error(`${selector} is not on screen`)
      return { left: Math.round(found.x), right: Math.round(found.x + found.width), width: Math.round(found.width), height: Math.round(found.height) }
    }
    const width = await page.evaluate(() => window.innerWidth)
    await expectOneLineStatusBar(page)
    await expect(page.locator('.hx-rail')).toHaveCount(0)
    const side = await box('.hx-ws-page .hx-side')
    const lastTab = await box('.hx-ws-page .hx-sections [data-rail="mocks"]')
    expect(lastTab.right).toBeLessThanOrEqual(side.right)

    await page.locator('[data-rail="history"]').click()
    await expect(page.locator('.hx-hrun').first()).toBeVisible()
    const list = await box('.hx-history > .hx-hlist')
    const detail = await box('.hx-history > .hx-hdetail')
    console.log('HISTORY', JSON.stringify({ width, list, detail }))
    expect(list.width).toBeGreaterThanOrEqual(300)
    expect(list.height).toBeGreaterThanOrEqual(120)
    expect(detail.height).toBeGreaterThanOrEqual(200)
    expect(detail.right).toBeLessThanOrEqual(width)
    expect((await box('.hx-hrun-url')).width).toBeGreaterThanOrEqual(200)

    await page.locator('[data-rail="runner"]').click()
    const cards = page.locator('.hx-runner > .hx-card')
    await expect(cards.first()).toBeVisible()
    const config = await box('.hx-runner > .hx-card')
    console.log('RUNNER', JSON.stringify(config))
    expect(config.width).toBeGreaterThanOrEqual(240)
    expect(config.right).toBeLessThanOrEqual(width)

    await page.locator('[data-rail="mocks"]').click()
    await expect(page.locator('.hx-mock').first()).toBeVisible()
    const mock = await box('.hx-mock')
    console.log('MOCKS', JSON.stringify(mock))
    expect(mock.width).toBeGreaterThanOrEqual(440)
    expect(mock.right).toBeLessThanOrEqual(width)
  } finally { await closeApp(app) }
})
