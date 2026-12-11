import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

async function useFakeDevops(page: Page): Promise<void> {
  await page.evaluate(() => localStorage.setItem('dawsha.devops.fake', '1'))
  await page.reload()
  await page.waitForSelector('html[data-ready="true"]', { timeout: 30_000 })
}

test('Connected accounts shows sign-in states and saves brief preferences', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await useFakeDevops(page)
    await page.locator('#settings-button').click()
    await page.getByRole('tab', { name: 'Connected accounts' }).click()
    const github = page.locator('[data-provider="github"]')
    const azure = page.locator('[data-provider="azure"]')
    await expect(github).toContainText('Connected through the CLI as sam.')
    await expect(azure).toContainText('Signed out')
    await expect(azure).toContainText('az login')
    await expect(azure.getByRole('button', { name: 'Copy command' })).toBeVisible()
    await azure.getByRole('button', { name: 'Use a token instead' }).click()
    const token = page.getByRole('dialog', { name: 'Use a token for Azure DevOps' })
    await expect(token.getByLabel('Personal access token', { exact: true })).toHaveAttribute('type', 'password')
    await token.getByLabel('Personal access token', { exact: true }).fill('test-personal-token')
    await token.getByRole('button', { name: 'Check and save token' }).click()
    await expect(azure).toContainText('Connected through a personal access token')
    await page.evaluate(() => {
      const fixture = (window as Window & { __dawshaDevopsFake?: { setAccounts(value: unknown[]): void } }).__dawshaDevopsFake
      fixture?.setAccounts([
        { provider: 'github', host: 'github.com', state: 'cliMissing' },
        { provider: 'azure', host: 'dev.azure.com', state: 'missingPermission' }
      ])
    })
    await azure.getByRole('button', { name: 'Check again' }).click()
    await expect(github).toContainText('CLI missing')
    await expect(azure).toContainText('Missing permission')
    await page.getByRole('switch', { name: 'Show Smoke in brief' }).uncheck()
    await page.getByLabel('Refresh', { exact: true }).selectOption('10')
    await expect.poll(async () => (await page.evaluate(() => window.gridApi.getSettings())).settings.devops)
      .toEqual({ refreshMinutes: 10, hiddenProjectIds: ['smoke'] })
  } finally {
    await closeApp(app)
  }
})

test('Brief ranks delivery work and opens the selected item with Enter', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1024, height: 728 }))
    await useFakeDevops(page)
    await page.locator('#brief-button').click()
    const brief = page.getByRole('main', { name: 'Morning brief' })
    const queue = brief.getByRole('listbox', { name: 'Triage queue' })
    await expect(brief.getByRole('heading', { name: '3 things need you' })).toBeVisible()
    await expect(queue.getByRole('option').first()).toContainText('Pipeline failed')
    await expect(queue.getByRole('option').first()).toContainText('GitHub')
    await queue.getByRole('option').first().focus()
    await page.keyboard.press('ArrowDown')
    await expect(queue.getByRole('option', { selected: true })).toContainText('Review the receipt summary')
    await expect(brief.getByRole('heading', { name: 'Review the receipt summary' })).toBeVisible()
    await page.keyboard.press('ArrowUp')
    await page.keyboard.press('Enter')
    await expect(page.getByRole('main', { name: 'Pull request review' })).toBeVisible()
  } finally {
    await closeApp(app)
  }
})
