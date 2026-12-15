import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

test('selected local ASP.NET service shows live GETs without a file', async () => {
  const port = Number(process.env.DAWSHA_TEST_ASPNET_PORT)
  test.skip(!Number.isInteger(port) || port < 1024 || port > 65535, 'Needs a local ASP.NET test service')
  const { app, page } = await launchApp(createSandbox())
  try {
    await page.locator('#services-button').click()
    const view = page.locator('.services-view')
    await view.locator('button.svc-row').filter({ hasText: ':' + port }).first().click()
    await expect(view.locator('.svc-log-kind')).toContainText('Live HTTP', { timeout: 12000 })
    const routes = (process.env.DAWSHA_TEST_ROUTES || '/').split(',')
    for (const route of routes) {
      const id = 'manual-test-' + crypto.randomUUID().slice(0, 10)
      const result = await fetch('http://localhost:' + port + route, { headers: { 'X-Correlation-Id': id }, redirect: 'manual' })
      await result.body?.cancel()
      console.log(id, result.status)
      await view.locator('.svc-head').getByText('Refresh').click()
      await expect.poll(async () => view.locator('.svc-line').filter({hasText: 'GET ' + route}).filter({hasText: String(result.status)}).count(), { timeout: 10000 }).toBeGreaterThan(0)
    }
  } finally { await closeApp(app) }
})
