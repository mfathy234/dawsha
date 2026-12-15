import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const panel = (page: Page) => page.getByRole('dialog', { name: 'Clipboard history' })

async function copy(page: Page, text: string): Promise<void> {
  await page.evaluate((value) => window.gridApi.writeClipboard(value), text)
}

test('records what is copied, searches, pins, pastes into a session, deletes with a named confirm and keeps secrets out', async () => {
  const sandbox = createSandbox()
  const first = await launchApp(sandbox)
  try {
    const { page } = first
    await page.getByRole('button', { name: /^New (Claude|Codex) session in Smoke$/ }).click()
    await expect(page.locator('.pane')).toHaveCount(1)

    await copy(page, 'SELECT * FROM public.orders LIMIT 10;')
    await copy(page, 'npm run dev')
    await copy(page, 'ghp_abcdefghijklmnopqrstuvwxyz0123456789')
    await copy(page, 'DB_PASSWORD=hunter2hunter2')
    await copy(page, 'http://localhost:2007/swagger/v1/swagger.json')

    await page.locator('#clipboard-button').click()
    await expect(panel(page)).toBeVisible()
    const rows = panel(page).locator('.clip-row')
    await expect(rows).toHaveCount(3)
    await expect(rows.first()).toContainText('http://localhost:2007/swagger/v1/swagger.json')
    await expect(rows.first().locator('.clip-kind')).toHaveText('URL')
    await expect(panel(page)).not.toContainText('ghp_')
    await expect(panel(page)).not.toContainText('hunter2')

    await panel(page).locator('#clipboard-search').fill('npm')
    await expect(rows).toHaveCount(1)
    await panel(page).locator('#clipboard-search').fill('nothing here')
    await expect(panel(page)).toContainText('No matching clips')
    await panel(page).locator('#clipboard-search').fill('')
    await expect(rows).toHaveCount(3)

    await rows.filter({ hasText: 'npm run dev' }).getByRole('button', { name: 'Pin npm run dev' }).click()
    await panel(page).locator('#clipboard-pinned').click()
    await expect(rows).toHaveCount(1)
    await panel(page).locator('#clipboard-recent').click()

    const term = await page.locator('.term-host.active').first().getAttribute('data-term-id')
    await rows.filter({ hasText: 'npm run dev' }).getByRole('button', { name: 'Paste to session' }).click()
    await expect(panel(page)).toHaveCount(0)
    await expect.poll(() => page.evaluate((id) => (window as unknown as { __grid: { lastInput(id: string): string } }).__grid.lastInput(id ?? ''), term)).toContain('npm run dev')

    await page.locator('#clipboard-button').click()
    await rows.filter({ hasText: 'SELECT' }).getByRole('button', { name: /^Delete SELECT/ }).click()
    const confirm = page.getByRole('alertdialog', { name: 'Delete this clip?' })
    await expect(confirm).toContainText('SELECT * FROM public.orders LIMIT 10;')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(rows).toHaveCount(3)
    await rows.filter({ hasText: 'SELECT' }).getByRole('button', { name: /^Delete SELECT/ }).click()
    await confirm.getByRole('button', { name: 'Delete "SELECT * FROM public.orders LIMIT 10;"' }).click()
    await expect(rows).toHaveCount(2)

    await panel(page).getByRole('button', { name: 'Clear unpinned' }).click()
    const clear = page.getByRole('alertdialog', { name: 'Clear unpinned clips?' })
    await expect(clear).toContainText('1 unpinned clip will be removed')
    await clear.getByRole('button', { name: 'Clear 1 unpinned clip' }).click()
    await expect(rows).toHaveCount(1)
    await expect(rows).toContainText('npm run dev')
  } finally {
    await closeApp(first.app)
  }

  const file = join(sandbox.userData, 'clipboard-history.bin')
  expect(existsSync(file)).toBe(true)
  expect(readFileSync(file).toString('utf8')).not.toContain('npm run dev')

  const second = await launchApp(sandbox)
  try {
    await second.page.locator('#clipboard-button').click()
    await expect(panel(second.page).locator('.clip-row')).toHaveCount(1)
    await expect(panel(second.page)).toContainText('npm run dev')
  } finally {
    await closeApp(second.app)
  }
})

test('the top bar keeps all its tools inside the window at 1024 pixels', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setContentSize(1024, 728))
    await expect.poll(() => page.evaluate(() => window.innerWidth)).toBeLessThanOrEqual(1040)
    const result = await page.evaluate(() => {
      const bar = document.querySelector('.topbar') as HTMLElement
      const tools = ['#search-button', '#clipboard-button', '#notifications-button', '#settings-button'].map((selector) => document.querySelector(selector)!.getBoundingClientRect())
      return { scroll: bar.scrollWidth - bar.clientWidth, inside: tools.every((box) => box.right <= window.innerWidth && box.left >= 0 && box.width > 0), ordered: tools.every((box, index) => index === 0 || box.left >= tools[index - 1].right - 1) }
    })
    expect(result.scroll).toBeLessThanOrEqual(1)
    expect(result.inside).toBe(true)
    expect(result.ordered).toBe(true)
  } finally {
    await closeApp(app)
  }
})
