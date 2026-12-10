import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const CURL = "curl -X POST 'https://example.test/api/items?page=2' -H 'Content-Type: application/json' -H 'X-Trace: abc' --data-raw '{\"name\":\"Ada\"}'"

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

test('HTTP offers the way back to the session, focuses the URL, and keeps focus across a send', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
    await expect(page.locator('.pane')).toHaveCount(1)
    await page.locator('#http-button').click()
    await expect(page.locator('#http-view')).toBeVisible()
    await expect(page.locator('#hx-back')).toContainText('Back to')
    await expect(page.locator('#hx-url')).toBeFocused()
    await page.locator('#hx-url').fill('https://example.test/ping')
    await page.locator('#hx-url').press('Enter')
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await expect(page.locator('#hx-url')).toBeFocused()
    await page.keyboard.press('Control+t')
    await expect(page.locator('.hx-rtab')).toHaveCount(2)
    await expect(page.locator('#hx-url')).toBeFocused()
    await expect(page.locator('[data-req-tab="body"] .hx-n')).toHaveCount(0)
    const checkbox = await page.locator('.hx-kv th.c').first().evaluate((el) => el.getBoundingClientRect().width)
    expect(checkbox).toBeLessThan(60)
    await page.locator('#hx-back').click()
    await expect(page.locator('.pane')).toHaveCount(1)
    await expect(page.locator('#http-view')).toBeHidden()
  } finally {
    await closeApp(app)
  }
})

test('the session HTTP tab fills headers and body from a pasted curl and shows the sending row', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
    await expect(page.locator('.pane')).toHaveCount(1)
    await page.locator('#layout-panel').click()
    const panel = page.locator('.side-panel')
    await panel.getByRole('tab', { name: /^HTTP/ }).click()
    await expect(panel.locator('#hx-quick-detail')).toBeHidden()
    await pasteInto(page, '#hx-quick-url', CURL)
    await expect(panel.locator('.hx-method')).toContainText('POST')
    await expect(panel.locator('#hx-quick-url')).toHaveValue('https://example.test/api/items?page=2')
    await expect(panel.locator('.hx-quick-row')).toHaveCount(2)
    await expect(panel.locator('.hx-quick-body')).toHaveValue(/"name": "Ada"/)
    await panel.locator('.hx-quick-row input').first().fill('X-Edited')
    await panel.locator('#hx-quick-send').click()
    await expect(panel.locator('.hx-quick-sending')).toContainText('Sending')
    await expect(panel.locator('#hx-quick-cancel')).toBeVisible()
    await expect(panel.locator('#hx-quick-hint')).toContainText('Sent.')
    await expect(panel.locator('.hx-call').first()).toContainText('/api/items')
  } finally {
    await closeApp(app)
  }
})

test('the History screen filters with the shared dropdown, opens the newest call and copies it as cURL', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await page.locator('#http-button').click()
    await pasteInto(page, '#hx-url', CURL)
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await page.locator('[data-rail="history"]').click()
    await expect(page.locator('#http-view select')).toHaveCount(0)
    await expect(page.locator('.hx-hrun.on')).toHaveCount(1)
    await expect(page.locator('#hx-copy-curl')).toBeVisible()
    await page.locator('#hx-hist-status').click()
    await expect(page.getByRole('menuitem', { name: /^4xx/ })).toBeVisible()
    await page.getByRole('menuitem', { name: /^4xx/ }).click()
    await expect(page.locator('#hx-hist-status')).toContainText('4xx')
    await page.locator('#hx-hist-status').click()
    await page.getByRole('menuitem', { name: 'Any status' }).click()
    await page.locator('#hx-open-run').click()
    await expect(page.locator('[data-req-tab="headers"] .hx-n')).toContainText(/[1-9]/)
    await expect(page.locator('#hx-method')).toContainText('POST')
  } finally {
    await closeApp(app)
  }
})

test('the split keeps its ratio, the previous response stays dimmed while sending, and Save can make a collection', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await page.locator('#http-button').click()
    await expect(page.locator('.hx-tree .hx-node').first()).toBeVisible()
    await page.locator('[aria-label="Response beside"]').click()
    const gutter = page.locator('.hx-gutter')
    await expect(gutter).toHaveAttribute('aria-orientation', 'vertical')
    const before = await page.locator('.hx-reqarea').evaluate((el) => el.getBoundingClientRect().width)
    await gutter.focus()
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('ArrowRight')
    await expect(gutter).toHaveAttribute('aria-valuenow', '56')
    const after = await page.locator('.hx-reqarea').evaluate((el) => el.getBoundingClientRect().width)
    expect(after).toBeGreaterThan(before)
    await page.reload()
    await page.waitForSelector('html[data-ready="true"]', { timeout: 30_000 })
    await page.locator('#http-button').click()
    await expect(page.locator('.hx-gutter')).toHaveAttribute('aria-valuenow', '56')

    await page.locator('#hx-url').fill('https://example.test/ping')
    await page.locator('#hx-url').press('Enter')
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await page.locator('#hx-url').fill('https://example.test/slow')
    await page.locator('#hx-url').press('Enter')
    await expect(page.locator('.hx-previous')).toBeVisible()
    await expect(page.locator('.hx-resarea > .hx-res-meta')).toContainText('Sending')
    await page.keyboard.press('Escape')

    await page.keyboard.press('Control+s')
    const dialog = page.getByRole('dialog', { name: 'Save request' })
    await dialog.locator('[id^="hx-save-where-"]').click()
    await page.getByRole('menuitem', { name: /^New collection/ }).click()
    await dialog.getByLabel('New collection name').fill('Scratch')
    await dialog.getByRole('button', { name: 'Save request' }).click()
    await expect(dialog).toHaveCount(0)
    await expect(page.locator('.hx-tree .hx-node', { hasText: 'Scratch' })).toBeVisible()
  } finally {
    await closeApp(app)
  }
})
