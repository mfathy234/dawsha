import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'
import { editorOf } from './support/editorPage'

test('long file names leave room for adjacent tabs and keep the full path accessible', async ({}, info) => {
  const sandbox = createSandbox()
  const longName = 'customer-order-processing-validation-service.integration.test.ts'
  mkdirSync(join(sandbox.projectFolder, 'src'))
  writeFileSync(join(sandbox.projectFolder, 'src', longName), 'export const valid = true')
  writeFileSync(join(sandbox.projectFolder, 'src', 'orders.ts'), 'export function total(items: number[]) {\n  return items.reduce((a, b) => a + b, 0)\n}\n')
  writeFileSync(join(sandbox.projectFolder, 'README.md'), '# Orders')
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1440, height: 880 })
    await page.locator('#files-button').click()
    await page.locator('#files-empty').getByRole('button', { name: 'Search in project' }).click()
    await expect(page.locator('#files-mode-search')).toHaveAttribute('aria-selected', 'true')
    await page.locator('#files-mode-files').click()
    await page.locator('.files-row[data-path="src"]').click()
    await page.locator(`.files-row[data-path="src/${longName}"]`).click()
    await page.locator('.files-tab.active').dispatchEvent('dblclick')
    await page.locator('.files-row[data-path="src/orders.ts"]').click()
    await expect(page.locator('.files-tabs .files-tab')).toHaveCount(2)
    await expect(page.locator('#files-crumb')).toHaveAttribute('title', 'src/orders.ts')
    await expect(editorOf(page).content).toContainText('reduce')
    const tab = page.locator(`.files-tab[data-path="src/${longName}"]`)
    for (const width of [1440, 960]) {
      await page.setViewportSize({ width, height: 800 })
      await page.screenshot({ path: info.outputPath(`files-${width}.png`) })
      await expect.poll(async () => {
        const box = await tab.boundingBox()
        return box !== null && box.width > 0 && box.width <= 300
      }, { message: `visible file tab no wider than 300px at ${width}px` }).toBe(true)
      expect(await page.locator('.files-bar').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true)
    }
    await tab.click()
    await expect(page.locator('#files-crumb')).toHaveAttribute('title', `src/${longName}`)
  } finally { await closeApp(app) }
})
