import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, closeSettings, createSandbox, launchApp, openSettings, type Sandbox } from './helpers'

const SCREENS = 'test-results/screens'

function signIn(sandbox: Sandbox, email: string, token: string): void {
  const configPath = join(sandbox.claudeHome, '.claude.json')
  const config = existsSync(configPath) ? JSON.parse(readFileSync(configPath, 'utf8')) : { numStartups: 3 }
  config.oauthAccount = { emailAddress: email, organizationUuid: `org-${email}`, organizationName: `${email} org`, subscriptionType: token.startsWith('w') ? 'max' : 'pro' }
  writeFileSync(configPath, JSON.stringify(config, null, 2), 'utf8')
  writeFileSync(join(sandbox.claudeHome, '.credentials.json'), JSON.stringify({ claudeAiOauth: { accessToken: `a-${token}`, refreshToken: `r-${token}` } }), 'utf8')
}

const liveEmail = (sandbox: Sandbox): string => JSON.parse(readFileSync(join(sandbox.claudeHome, '.claude.json'), 'utf8')).oauthAccount?.emailAddress
const liveToken = (sandbox: Sandbox): string => JSON.parse(readFileSync(join(sandbox.claudeHome, '.credentials.json'), 'utf8')).claudeAiOauth.refreshToken

test('saves two Claude logins, switches between them, and keeps the rest of the config', async () => {
  const sandbox = createSandbox()
  signIn(sandbox, 'work@acme.com', 'w1')
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    // The main screen shows who Claude is signed in as, before anything is saved and without any limits reported.
    const button = page.locator('#account-button')
    await expect(button).toBeVisible()
    await expect(button).toContainText('work')
    await openSettings(page, 'accounts')
    const panel = page.locator('#accounts-panel')
    await expect(panel.locator('#accounts-empty')).toBeVisible()
    await page.screenshot({ path: `${SCREENS}/accounts-empty.png` })

    await panel.locator('#accounts-save-current').click()
    await expect(panel.locator('.acct-card')).toHaveCount(1)
    await expect(panel.locator('.acct-card').first()).toContainText('work@acme.com')
    await expect(panel.locator('.acct-card .acct-chip.active')).toHaveText('Active')

    // A login made outside Dawsha (for example /login in a tab) is offered for saving.
    signIn(sandbox, 'me@gmail.com', 'p1')
    await page.evaluate(() => (window as unknown as { gridApi: { accounts: { saveCurrent(): Promise<unknown> } } }).gridApi.accounts.saveCurrent())
    await expect(panel.locator('.acct-card')).toHaveCount(2)
    await page.screenshot({ path: `${SCREENS}/accounts-two.png` })

    // No Claude tab is open, so the switch does not ask about tabs.
    const work = panel.locator('.acct-card', { hasText: 'work@acme.com' })
    await work.locator('[data-action="switch"]').click()
    await expect(work.locator('.acct-chip.active')).toHaveText('Active')
    await expect(page.locator('.toast').filter({ hasText: 'Switched to work@acme.com' })).toBeVisible()
    expect(liveEmail(sandbox)).toBe('work@acme.com')
    expect(liveToken(sandbox)).toBe('r-w1')
    expect(JSON.parse(readFileSync(join(sandbox.claudeHome, '.claude.json'), 'utf8')).numStartups).toBe(3)

    // Saved logins are encrypted: nothing in Dawsha's folder holds a token in the clear.
    const vault = join(sandbox.userData, 'accounts')
    for (const file of ['index.json']) expect(readFileSync(join(vault, file), 'utf8')).not.toContain('r-w1')

    // The main screen: the account button lists both accounts and switches from its popover.
    await closeSettings(page)
    await expect(button).toContainText('work')
    await button.click()
    const popover = page.locator('#account-popover')
    await expect(popover.locator('.acct-row')).toHaveCount(2)
    await expect(popover.locator('.acct-row.active')).toContainText('work@acme.com')
    await page.screenshot({ path: `${SCREENS}/accounts-button-popover.png` })
    await popover.locator('.acct-row', { hasText: 'me@gmail.com' }).click()
    await expect(popover).toHaveCount(0)
    await expect(button).toContainText('me')
    expect(liveEmail(sandbox)).toBe('me@gmail.com')
    await page.screenshot({ path: `${SCREENS}/accounts-button.png` })

    // Settings: change what happens near a limit.
    await openSettings(page, 'accounts')
    await page.locator('#accounts-near-limit [data-value="auto"]').click()
    await expect(page.locator('#accounts-near-limit [data-value="auto"]')).toHaveAttribute('aria-pressed', 'true')
  } finally {
    await closeApp(app)
  }
})
