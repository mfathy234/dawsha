import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

async function useFakeHttp(page: Page): Promise<void> {
  await page.evaluate(() => window.localStorage.setItem('dawsha.http.fake', '1'))
  await page.reload()
  await page.waitForSelector('html[data-ready="true"]', { timeout: 30_000 })
}

async function pasteInto(page: Page, selector: string, text: string): Promise<void> {
  await page.locator(selector).focus()
  await page.evaluate(([target, value]) => {
    const data = new DataTransfer()
    data.setData('text', value)
    document.querySelector(target)!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  }, [selector, text])
}

async function openTool(page: Page, id: string): Promise<void> {
  if (!(await page.locator('#tools-view').isVisible())) await page.locator('#tools-button').click()
  await expect(page.locator('#tools-view')).toBeVisible()
  await page.locator(`[data-rail="${id}"]`).click()
}

test('the regex tester, text diff and dev converter work and fit at 1024 wide', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await openTool(page, 'regex')
    await page.locator('[data-preset="semver"]').click()
    await expect(page.locator('#hx-rx-status')).toContainText('3 matches')
    await expect(page.locator('.hx-rx-hit')).toHaveCount(3)
    await page.locator('#hx-rx-pattern').fill('(')
    await expect(page.locator('#hx-rx-error')).not.toBeEmpty()
    await page.locator('#hx-rx-pattern').fill('a*')
    await page.locator('#hx-rx-input').fill('baab')
    await expect(page.locator('#hx-rx-status')).toContainText('match')

    await openTool(page, 'diff')
    await page.locator('#hx-df-left').fill('a\nb\nc')
    await page.locator('#hx-df-right').fill('a\nx\nc')
    await expect(page.locator('#hx-df-summary')).toContainText('+1 added, -1 removed')
    await page.locator('#hx-df-swap').click()
    await expect(page.locator('#hx-df-left')).toHaveValue('a\nx\nc')

    await openTool(page, 'converter')
    await page.locator('#hx-cv-ts').fill('1700000000')
    await expect(page.locator('#hx-cv-ts-out')).toContainText('2023-11-14T22:13:20.000Z')
    await page.locator('#hx-cv-cron').fill('0 0 31 2 *')
    await expect(page.locator('#hx-cv-cron-desc')).toHaveText('')
    await page.locator('#hx-cv-cron').fill('*/15 * * * *')
    await expect(page.locator('#hx-cv-cron-out li')).toHaveCount(5)
    await page.locator('#hx-cv-enc-in').fill('héllo')
    await expect(page.locator('#hx-cv-enc-out')).toHaveValue('aMOpbGxv')
    await page.locator('[data-value="hex"]').click()
    await expect(page.locator('#hx-cv-enc-out')).toHaveValue('68c3a96c6c6f')
  } finally {
    await closeApp(app)
  }
})

test('a pinned baseline adds a Diff tab, and the environment matrix hides secrets', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await page.locator('#http-button').click()
    await expect(page.locator('.hx-tree .hx-node', { hasText: 'Service stock' }).first()).toBeVisible()
    await pasteInto(page, '#hx-url', "curl -X GET 'https://example.test/api/items'")
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await expect(page.locator('[data-res-tab="diff"]')).toHaveCount(0)
    await page.locator('#hx-pin-baseline').click()
    await page.locator('#hx-send').click()
    await expect(page.locator('[data-res-tab="diff"]')).toBeVisible()
    await page.locator('[data-res-tab="diff"]').click()
    await expect(page.locator('#hx-diff-summary')).toContainText('Status')
    await page.locator('#hx-unpin-baseline').click()
    await expect(page.locator('[data-res-tab="diff"]')).toHaveCount(0)

    await page.locator('[data-rail="envs"]').click()
    await page.locator('#hx-env-mode button', { hasText: 'Matrix' }).click()
    await expect(page.locator('#hx-mx')).toBeVisible()
    await expect(page.locator('#hx-mx')).not.toContainText('eyJhbGciOiJSUzI1NiIs')
    await page.locator('#hx-env-mode button', { hasText: 'Editor' }).click()
    await expect(page.locator('#hx-add-var')).toBeVisible()
  } finally {
    await closeApp(app)
  }
})
