import { resolve } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

test('Agents manages local schedules and switches to the monitor', async () => {
  const { app, page } = await launchApp(createSandbox(), {
    DAWSHA_CLAUDE_COMMAND: process.execPath,
    DAWSHA_CLAUDE_ARGS: JSON.stringify([resolve(__dirname, '../support/fakeAgent.cjs'), 'claude'])
  })
  try {
    await page.locator('#background-button').click()
    const agents = page.locator('.crew-view')
    const schedules = agents.getByRole('button', { name: 'Schedules', exact: true })
    await schedules.click()
    await agents.getByRole('button', { name: '+ New schedule' }).click()
    const dialog = page.getByRole('dialog', { name: 'New schedule' })
    await dialog.getByLabel('Name').fill('Morning review')
    await dialog.locator('#schedule-repeat-trigger').click()
    await page.getByRole('option', { name: 'Daily', exact: true }).click()
    const time = new Date().getHours() < 12 ? '17:45' : '08:15'
    await dialog.getByLabel('Time').fill(time)
    await dialog.getByLabel('Prompt').fill('Review recent changes')
    await dialog.getByRole('button', { name: 'Create schedule' }).click()
    const row = agents.locator('.schedule-row').filter({ hasText: 'Morning review' })
    await expect(row).toContainText('Daily · ' + time)
    await row.getByRole('button', { name: 'Pause' }).click()
    await expect(row).toContainText('Paused')
    await agents.getByRole('button', { name: 'Monitor', exact: true }).click()
    await expect(agents.getByRole('heading', { name: 'Active runs' })).toBeVisible()
    await schedules.click()
    await row.getByRole('button', { name: 'Resume' }).click()
    await expect(row).toContainText('Scheduled')
    await row.getByRole('button', { name: 'Delete' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
    await expect(row).toHaveCount(0)
    await agents.getByRole('button', { name: 'My agents' }).click()
    await expect(agents.locator('.crew-roster')).toBeVisible()
  } finally {
    await closeApp(app)
  }
})
