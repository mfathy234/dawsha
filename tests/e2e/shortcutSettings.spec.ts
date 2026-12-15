import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const key = (page: Page, id: string) => page.locator(`[data-shortcut-id="${id}"]`)

async function openShortcuts(page: Page): Promise<void> {
  await page.locator('#settings-button').click()
  await page.locator('#settings-tab-shortcuts').click()
  await expect(page.locator('#shortcut-list')).toBeVisible()
}

async function search(page: Page, text: string): Promise<void> {
  await page.locator('#shortcut-search').fill(text)
  await expect(page.locator('.shortcut-row')).not.toHaveCount(0)
}

test('rebinds a shortcut by recording keys, detects conflicts, resets one and all, and the sheet and palette show the new key', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await openShortcuts(page)
    await search(page, 'Open Work')
    await expect(key(page, 'view.work')).toContainText('Shift')

    await key(page, 'view.work').click()
    await expect(key(page, 'view.work')).toHaveText('Press keys…')
    await page.keyboard.press('Escape')
    await expect(key(page, 'view.work')).not.toHaveText('Press keys…')

    await key(page, 'view.work').click()
    await page.keyboard.press('Control+Alt+J')
    await expect(key(page, 'view.work')).toContainText('J')
    await expect(key(page, 'view.work')).toContainText('Alt')
    await expect(page.locator('[data-shortcut-reset="view.work"]')).toBeVisible()

    // The old key no longer opens Work; the new one does, from another page.
    await page.locator('#settings-back').click()
    await page.keyboard.press('Control+Shift+W')
    await expect(page.locator('#work-button')).toHaveAttribute('aria-pressed', 'false')
    await page.keyboard.press('Control+Alt+J')
    await expect(page.locator('#work-button')).toHaveAttribute('aria-pressed', 'true')

    // The shortcuts sheet and the palette list the user's key.
    await page.keyboard.press('Control+/')
    await page.locator('.shortcuts-search').fill('Open Work')
    await expect(page.locator('.shortcuts-list li', { hasText: 'Open Work' })).toContainText('Ctrl+Alt+J')
    await page.keyboard.press('Escape')
    await page.keyboard.press('Control+k')
    await page.locator('#palette-input').fill('Open Work')
    await expect(page.locator('.palette-row[data-command="view.work"]')).toContainText('Alt')
    await page.keyboard.press('Escape')

    await openShortcuts(page)
    await search(page, 'Open Home')
    await key(page, 'view.home').click()
    await page.keyboard.press('Control+,')
    await expect(page.locator('.shortcut-conflict')).toContainText('Ctrl+, is already used by Open Settings.')
    await page.locator('#shortcut-conflict-cancel').click()
    await expect(page.locator('.shortcut-conflict')).toHaveCount(0)
    await expect(key(page, 'view.home')).toHaveText('Not set')

    // Keys Dawsha keeps for itself cannot be taken.
    await key(page, 'view.home').click()
    await page.keyboard.press('Control+Shift+P')
    await expect(page.locator('.shortcut-conflict')).toContainText('already used by Open the command palette')
    await expect(page.locator('#shortcut-replace')).toHaveCount(0)
    await page.locator('#shortcut-conflict-cancel').click()

    // Replace moves a key from one command to the other.
    await key(page, 'view.home').click()
    await page.keyboard.press('Control+Alt+J')
    await page.locator('#shortcut-replace').click()
    await expect(key(page, 'view.home')).toContainText('J')
    await search(page, 'Open Work')
    await expect(key(page, 'view.work')).toHaveText('Not set')
    await search(page, 'Open Home')

    await page.locator(`[data-shortcut-reset="view.home"]`).click()
    await expect(key(page, 'view.home')).toHaveText('Not set')
    await expect.poll(() => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8')).keybindings, { timeout: 5000 }).toEqual({ 'view.work': '' })

    await page.locator('#shortcut-restore-all').click()
    const dialog = page.getByRole('alertdialog', { name: 'Restore default shortcuts?' })
    await expect(dialog).toContainText('1 shortcut you changed')
    await dialog.getByRole('button', { name: 'Restore 1 shortcut' }).click()
    await search(page, 'Open Work')
    await expect(key(page, 'view.work')).toContainText('Shift')
    await expect(page.locator('#shortcut-restore-all')).toBeDisabled()
  } finally {
    await closeApp(app)
  }
})

test('a saved shortcut is used after a restart', async () => {
  const sandbox = createSandbox()
  const first = await launchApp(sandbox)
  try {
    await openShortcuts(first.page)
    await search(first.page, 'Open Work')
    await key(first.page, 'view.work').click()
    await first.page.keyboard.press('Control+Alt+J')
    await expect(key(first.page, 'view.work')).toContainText('J')
  } finally {
    await closeApp(first.app)
  }
  const second = await launchApp(sandbox)
  try {
    await second.page.keyboard.press('Control+Alt+J')
    await expect(second.page.locator('#work-button')).toHaveAttribute('aria-pressed', 'true')
  } finally {
    await closeApp(second.app)
  }
})
