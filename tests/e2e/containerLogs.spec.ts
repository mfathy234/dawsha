import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

test('follow local Docker output and switch containers', async () => {
  test.skip(!process.env.DAWSHA_TEST_LOCAL_DOCKER, 'Requires a local Docker engine with active containers')
  const { app, page } = await launchApp(createSandbox())
  try {
    await page.locator('#services-button').click()
    const view = page.locator('.services-view')
    await view.locator('.svc-tabs').getByText('Containers').click()
    const rows = view.locator('.svc-container')
    await rows.first().waitFor()
    for (const row of await rows.all()) {
      await row.getByRole('button').click()
      await expect(row).toHaveAttribute('data-selected', 'true')
      await expect(view.locator('.svc-log-context')).toHaveText(await row.locator('strong').innerText())
      await expect.poll(async () => (await view.locator('.svc-line').count()) > 0 ||
        await view.getByText('No output from this container', { exact: false }).isVisible()).toBe(true)
      await view.getByRole('button', { name: 'Pause', exact: true }).click()
      await view.getByRole('button', { name: 'Resume', exact: true }).click()
    }
    await view.getByRole('button', { name: 'Project output' }).click()
    await expect(view.locator('.svc-tabs [aria-pressed=true]')).toHaveText('Logs')
  } finally { await closeApp(app) }
})
