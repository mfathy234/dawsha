import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

function put(root: string, rel: string, text: string): void {
  const full = join(root, ...rel.split('/'))
  mkdirSync(join(full, '..'), { recursive: true })
  writeFileSync(full, text)
}

function makeProject(sandbox: Sandbox): void {
  const root = sandbox.projectFolder
  put(root, 'src/OrdersController.ts', "import { OrderCache } from './OrderCache'\n\nexport class OrdersController {\n  private cache = new OrderCache()\n\n  getTotal(id: number): number {\n    return this.cache.read(id)\n  }\n}\n")
  put(root, 'src/OrderCache.ts', "export class OrderCache {\n  read(id: number): number {\n    return id\n  }\n}\n")
  put(root, 'src/store.ts', "export interface ThemeStore {\n  read(): string\n}\n")
  put(root, 'notes/Overview.md', '# Overview\n')
}

const input = (page: Page) => page.locator('#goto-input')
const rows = (page: Page) => page.locator('.goto-row')

async function openFiles(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1024, height: 728 })
  await page.locator('#files-button').click()
  await page.locator('.files-row[data-path="src"]').click()
  await page.locator('.files-row[data-path="src/store.ts"]').click()
  await expect(page.locator('.files-tab.active')).toContainText('store.ts')
}

test('Ctrl+T finds a type by its capitals and by CamelHumps, with the matched letters highlighted', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  makeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await page.keyboard.press('Control+t')
    await expect(input(page)).toBeFocused()
    await expect(page.locator('.goto-group').first()).toContainText('Recent')

    await page.keyboard.type('OC')
    const file = rows(page).filter({ hasText: 'OrdersController.ts' }).first()
    await expect(file).toBeVisible()
    await expect(file.locator('.goto-name mark')).toHaveText(['O', 'C'])
    await expect(file.locator('.goto-detail')).toContainText('src')
    await expect(rows(page).filter({ hasText: 'OrderCache.ts' })).toHaveCount(1)
    await expect(rows(page).filter({ hasText: 'store.ts' })).toHaveCount(0)
    await page.screenshot({ path: 'test-results/screens/goto-camel.png' })

    await input(page).fill('oCtrl')
    await expect(rows(page).filter({ hasText: 'OrdersController.ts' }).first()).toBeVisible()
    await expect(rows(page).filter({ hasText: 'OrderCache.ts' })).toHaveCount(0)

    await expect(rows(page).filter({ hasText: 'OrdersController' }).locator('.goto-kind', { hasText: 'class' })).toHaveCount(1, { timeout: 15_000 })
    await rows(page).filter({ has: page.locator('.goto-kind', { hasText: 'class' }) }).first().click()
    await expect(page.locator('.files-tab.active')).toContainText('OrdersController.ts')
    await expect(page.locator('#files-status-pos')).toContainText('Ln 3')
    await expect(input(page)).toHaveCount(0)
  } finally {
    await closeApp(app)
  }
})

test('the prefixes narrow the search, Enter opens a file and a colon goes to a line', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  makeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await page.keyboard.press('Control+t')

    await page.keyboard.type('/over')
    await expect(rows(page)).toHaveCount(1)
    await expect(rows(page).first()).toContainText('Overview.md')
    await expect(page.locator('.goto-tabs')).toBeHidden()

    await input(page).fill('>go to everything')
    await expect(rows(page).first()).toContainText('Go to Everything')
    await expect(rows(page).first().locator('kbd').first()).toHaveText('Ctrl+T')

    await input(page).fill('#getTotal')
    await expect(rows(page).first()).toContainText('getTotal', { timeout: 15_000 })

    await input(page).fill('/OrdersC')
    await expect(rows(page).first()).toContainText('OrdersController.ts')
    await page.keyboard.press('Enter')
    await expect(page.locator('.files-tab.active')).toContainText('OrdersController.ts')
    await expect(page.locator('#files-status-pos')).toContainText('Ln 1')

    await page.keyboard.press('Control+g')
    await expect(input(page)).toHaveValue(':')
    await page.keyboard.type('6')
    await expect(rows(page)).toHaveCount(1)
    await expect(rows(page).first()).toContainText('Go to line 6')
    await page.keyboard.press('Enter')
    await expect(page.locator('#files-status-pos')).toContainText('Ln 6')

    await page.keyboard.press('Control+Shift+o')
    await expect(input(page)).toHaveAttribute('placeholder', /Symbols in OrdersController\.ts/)
    await page.keyboard.type('Orders')
    await page.keyboard.press('Enter')
    await expect(page.locator('#files-status-pos')).toContainText('Ln 3')
  } finally {
    await closeApp(app)
  }
})

test('the tabs and the filter shortcuts open the palette in their mode', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  makeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await page.keyboard.press('Control+Shift+t')
    await expect(input(page)).toHaveValue('/')
    await expect(page.locator('.goto-group')).toHaveText([/Files/])
    await page.keyboard.press('Escape')

    await page.keyboard.press('Control+Alt+Shift+t')
    await expect(input(page)).toHaveValue('#')
    await page.keyboard.press('Escape')

    await page.keyboard.press('Control+t')
    await page.keyboard.type('store')
    await page.locator('.goto-tabs button', { hasText: 'Files' }).click()
    await expect(page.locator('.goto-group')).toHaveText([/Files/])
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('Escape')
    await expect(input(page)).toHaveCount(0)
    await page.screenshot({ path: 'test-results/screens/goto-closed.png' })
  } finally {
    await closeApp(app)
  }
})
