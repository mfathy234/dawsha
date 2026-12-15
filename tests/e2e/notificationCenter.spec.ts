import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, closePaneViaActions, createSandbox, feedTerminal, launchApp, type Sandbox } from './helpers'

const CLAUDE_ID = '11111111-2222-4333-8444-555555555555'
const PROMPT = ['  npm test -- invoices', 'Do you want to run this command?', ' ❯ 1. Yes', '   2. No, and tell Claude what to do differently', ''].join('\r\n')
const SLOW = 15_000

function writeClaudeSession(sandbox: Sandbox): void {
  const dir = join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'))
  mkdirSync(dir, { recursive: true })
  writeFileSync(
    join(dir, `${CLAUDE_ID}.jsonl`),
    [
      JSON.stringify({ type: 'user', timestamp: '2026-10-08T09:12:00.000Z', message: { content: 'Add a dark mode toggle' } }),
      JSON.stringify({ type: 'ai-title', aiTitle: 'Add dark mode toggle' })
    ].join('\n') + '\n'
  )
}

async function raiseNotices(page: Page): Promise<void> {
  await page.keyboard.press('Control+Shift+R')
  await page.locator('.rp-row', { hasText: 'Add dark mode toggle' }).click()
  await expect(page.locator('.pane')).toHaveCount(1)
  await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
  await expect(page.locator('.pane')).toHaveCount(2)
  await closePaneViaActions(page.locator('.pane').first())
  await expect(page.locator('.pane')).toHaveCount(1)
  await page.locator('.toast').getByRole('button', { name: 'Dismiss notification' }).click()
  await page.locator('#new-session').click()
  await page.keyboard.press('Enter')
  await expect(page.locator('.pane')).toHaveCount(2, { timeout: 20_000 })
  const termId = await page.locator('.pane').first().locator('.term-host').first().getAttribute('data-term-id')
  await expect(async () => {
    await feedTerminal(page, termId ?? '', PROMPT)
    await expect(page.locator('#notifications-button')).toHaveAttribute('aria-label', 'Notifications, 2 unread', { timeout: 3000 })
  }).toPass({ timeout: SLOW })
}

const popover = (page: Page) => page.getByRole('dialog', { name: 'Notifications' })

test('the notification center filters by unread and source, marks all read and keeps its history across a restart', async () => {
  const sandbox = createSandbox()
  writeClaudeSession(sandbox)
  const first = await launchApp(sandbox)
  try {
    const { page } = first
    await raiseNotices(page)
    await page.locator('#notifications-button').click()
    await expect(popover(page).locator('.notification-item')).toHaveCount(2)
    await expect(popover(page).locator('.notification-time').first()).toContainText(/Needs you|App/)

    await popover(page).getByRole('button', { name: /^Unread 2$/ }).click()
    await expect(popover(page).locator('.notification-item')).toHaveCount(2)
    await popover(page).getByRole('button', { name: 'All', exact: true }).click()

    await popover(page).locator('#notifications-source').selectOption('needs')
    await expect(popover(page).locator('.notification-item')).toHaveCount(1)
    await expect(popover(page).locator('.notification-item')).toContainText(/needs you/)
    await popover(page).locator('#notifications-source').selectOption('app')
    await expect(popover(page).locator('.notification-item')).toHaveCount(1)
    await expect(popover(page).locator('.notification-item')).toContainText('Closed Add dark mode toggle')
    await popover(page).locator('#notifications-source').selectOption('all')

    await popover(page).getByRole('button', { name: 'Mark all read' }).click()
    await popover(page).getByRole('button', { name: 'Unread', exact: true }).click()
    await expect(popover(page)).toContainText('Nothing matches.')
    await page.keyboard.press('Escape')
  } finally {
    await closeApp(first.app)
  }

  expect(existsSync(join(sandbox.userData, 'notification-history.json'))).toBe(true)
  const second = await launchApp(sandbox)
  try {
    const { page } = second
    await page.locator('#notifications-button').click()
    await expect(popover(page).locator('.notification-item')).toHaveCount(2)
    await expect(popover(page)).toContainText('Closed Add dark mode toggle')
    await expect(popover(page)).toContainText(/in Smoke needs you/)
  } finally {
    await closeApp(second.app)
  }
})
