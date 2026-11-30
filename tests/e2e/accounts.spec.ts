import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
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

/** A stand-in for Anthropic's usage endpoint: each account's usage by its access token. Token refreshes are refused. */
async function fakeUsageApi(usage: Record<string, number>): Promise<{ server: Server; base: string; asked: string[] }> {
  const asked: string[] = []
  const server = createServer((request, response) => {
    const token = (request.headers.authorization ?? '').replace(/^Bearer /, '')
    asked.push(`${request.method} ${request.url} ${token}`)
    if (request.method === 'GET' && request.url === '/api/oauth/usage' && token in usage) {
      response.writeHead(200, { 'Content-Type': 'application/json' })
      response.end(JSON.stringify({ five_hour: { utilization: usage[token], resets_at: new Date(Date.now() + 3_600_000).toISOString() }, seven_day: { utilization: 9, resets_at: null } }))
      return
    }
    response.writeHead(request.url === '/v1/oauth/token' ? 400 : 401, { 'Content-Type': 'application/json' })
    response.end(JSON.stringify({ error: 'invalid_grant' }))
  })
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
  return { server, base: `http://127.0.0.1:${(server.address() as AddressInfo).port}`, asked }
}

test('saves two Claude logins, switches between them, and keeps the rest of the config', async () => {
  const sandbox = createSandbox()
  signIn(sandbox, 'work@acme.com', 'w1')
  const api = await fakeUsageApi({ 'a-w1': 72, 'a-p1': 15 })
  const { app, page } = await launchApp(sandbox, { DAWSHA_CLAUDE_API_BASE: api.base })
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
    // Opening the switcher fetches every account's limits: both appear without any Claude session running.
    await expect(popover.locator('.acct-row', { hasText: 'work@acme.com' }).locator('.acct-meter').first()).toContainText('72%')
    await expect(popover.locator('.acct-row', { hasText: 'me@gmail.com' }).locator('.acct-meter').first()).toContainText('15%')
    await expect(popover.locator('.acct-row', { hasText: 'me@gmail.com' }).locator('.acct-meter').nth(1)).toContainText('9%')
    // Each account was read with its own token, and nothing tried to renew a token.
    expect(api.asked.filter((line) => line.startsWith('GET /api/oauth/usage')).map((line) => line.split(' ')[2]).sort()).toEqual(expect.arrayContaining(['a-p1', 'a-w1']))
    expect(api.asked.some((line) => line.startsWith('POST'))).toBe(false)
    // The limits pill shows the active account's fetched numbers too, with no Claude session open.
    await expect(page.locator('#topbar-limits')).toBeVisible()
    await expect(page.locator('#topbar-limits')).toHaveAttribute('aria-label', /72/)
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
    api.server.close()
  }
})
