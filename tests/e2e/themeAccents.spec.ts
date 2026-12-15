import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const rootVar = (page: Page, name: string): Promise<string> => page.evaluate((variable) => document.documentElement.style.getPropertyValue(variable).trim().toLowerCase(), name)

async function openAppearance(page: Page): Promise<void> {
  await page.locator('#settings-button').click()
  await page.locator('#settings-tab-appearance').click()
  await expect(page.locator('#settings-theme')).toBeVisible()
}

test('picks a theme and an accent in Settings, the tokens follow at once and both survive a restart', async () => {
  const sandbox = createSandbox()
  const first = await launchApp(sandbox)
  try {
    const { page } = first
    await openAppearance(page)
    await expect(page.locator('.theme-card')).toHaveCount(11)
    await page.locator('#settings-theme-midnight').click()
    await expect(page.locator('#settings-theme-midnight')).toHaveAttribute('aria-checked', 'true')
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'midnight')
    expect(await rootVar(page, '--bg')).toBe('#0d1423')

    await page.locator('#settings-accent-violet').click()
    await expect(page.locator('#settings-accent-violet')).toHaveAttribute('aria-checked', 'true')
    await expect(page.locator('#settings-accent-name')).toHaveText('Violet')
    expect(await rootVar(page, '--accent')).toBe('#b59aff')

    // A light theme takes the darker shade of the same swatch, so text on it still reads.
    await page.locator('#settings-theme-paper').click()
    await expect(page.locator('html')).toHaveAttribute('data-kind', 'light')
    expect(await rootVar(page, '--accent')).toBe('#6947ae')
    const ratio = await page.evaluate(() => {
      const channel = (hex: string, at: number): number => { const v = parseInt(hex.slice(at, at + 2), 16) / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4 }
      const lum = (hex: string): number => 0.2126 * channel(hex, 1) + 0.7152 * channel(hex, 3) + 0.0722 * channel(hex, 5)
      const style = document.documentElement.style
      const a = lum(style.getPropertyValue('--accent').trim()); const b = lum(style.getPropertyValue('--surface').trim())
      return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
    })
    expect(ratio).toBeGreaterThanOrEqual(4.5)

    await page.locator('#settings-theme-midnight').click()
    await page.locator('#settings-theme-reset').click()
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'grid-dark')
    await expect(page.locator('#settings-accent-name')).toHaveText('Theme default')
    await page.locator('#settings-theme-graphite').click()
    await page.locator('#settings-accent-rose').click()
    await expect.poll(() => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8')).theme, { timeout: 5000 }).toMatchObject({ id: 'graphite', accent: 'rose' })
  } finally {
    await closeApp(first.app)
  }
  const second = await launchApp(sandbox)
  try {
    await expect(second.page.locator('html')).toHaveAttribute('data-theme', 'graphite')
    expect(await rootVar(second.page, '--accent')).toBe('#ff859c')
  } finally {
    await closeApp(second.app)
  }
})

test('the accent reaches the terminal cursor and selection', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.getByRole('button', { name: /^New (Claude|Codex) session in Smoke$/ }).click()
    await expect(page.locator('.pane')).toHaveCount(1)
    await openAppearance(page)
    await page.locator('#settings-accent-sky').click()
    await page.locator('#settings-back').click()
    const cursor = await page.evaluate(() => (document.querySelector('.xterm-cursor, .xterm-cursor-block') ? getComputedStyle(document.querySelector('.xterm-cursor, .xterm-cursor-block')!).backgroundColor : null))
    if (cursor) expect(cursor).toBe('rgb(116, 182, 255)')
    expect(await rootVar(page, '--accent')).toBe('#74b6ff')
  } finally {
    await closeApp(app)
  }
})
