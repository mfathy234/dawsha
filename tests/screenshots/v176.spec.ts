import { createServer, type Server } from 'node:http'
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { chromium, expect, test, type Page } from '@playwright/test'
import { closeApp, feedTerminal, type Sandbox } from '../e2e/helpers'
import { DEMO_ROOT, OUT as DOCS, folder, settle, writeClaudeSession } from './harness'
import { SITE, launchDemo, termIdOfPane } from './v17Demo'
import { makeRepo } from './v17Fixtures'

test.afterAll(() => rmSync(DEMO_ROOT, { recursive: true, force: true }))

type Clip = { x: number; y: number; width: number; height: number }

const boxOf = async (page: Page, selector: string, pad = 0): Promise<Clip> => {
  const box = await page.locator(selector).first().boundingBox()
  if (!box) throw new Error(`No box for ${selector}`)
  return { x: Math.max(0, Math.floor(box.x) - pad), y: Math.max(0, Math.floor(box.y) - pad), width: Math.ceil(box.width) + pad * 2, height: Math.ceil(box.height) + pad * 2 }
}

const spanOf = async (page: Page, first: string, last: string, pad = 16): Promise<Clip> => {
  const top = await boxOf(page, first)
  const bottom = await boxOf(page, last)
  const left = Math.min(top.x, bottom.x)
  const right = Math.max(top.x + top.width, bottom.x + bottom.width)
  return { x: left - pad, y: top.y - pad, width: right - left + pad * 2, height: bottom.y + bottom.height - top.y + pad * 2 }
}

const save = async (page: Page, targets: string[], clip?: Clip): Promise<void> => {
  const png = await page.screenshot(clip ? { clip } : undefined)
  for (const target of targets) writeFileSync(target, png)
}

const docs = (name: string): string => join(DOCS, name)
const site = (name: string): string => join(SITE, name)
const readSettings = (sandbox: Sandbox): any => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8'))

const CRLF = '\r\n'
const PROMPT = ['', '  npm test -- login', 'Do you want to run this command?', ' ❯ 1. Yes', '   2. No, and tell Claude what to do differently', ''].join(CRLF)

test('generates the sidebar zones screenshot', async () => {
  const quiet = ['design-system', 'infra-scripts', 'marketing-site', 'old-prototype']
  quiet.forEach((name, index) => makeRepo(folder(name), name, ['feature/tokens', 'chore/deploy-scripts', 'main-copy', 'spike/offline'][index], {}))
  const projects = [
    { id: 'acme-web', name: 'acme-web', defaultAgent: 'claude' },
    { id: 'billing-api', name: 'billing-api', defaultAgent: 'claude' },
    { id: 'mobile-shell', name: 'mobile-shell', defaultAgent: 'codex' },
    { id: 'docs-site', name: 'docs-site', defaultAgent: 'codex' },
    ...quiet.map((name) => ({ id: name, name, defaultAgent: 'claude', ...(name === 'design-system' ? { pinned: true } : {}) }))
  ].map((project) => ({ ...project, folder: folder(project.name) }))
  const { app, page } = await launchDemo({ projects })
  try {
    await page.locator('.pane-title', { hasText: 'Add dark mode toggle' }).click()
    await settle(page, 1200)
    await expect(page.locator('.quiet-sec')).toContainText('No sessions · 3')
    const rail = await boxOf(page, '.sidebar')
    const last = (await page.locator('.proj-group.zone-quiet').last().boundingBox())!
    await save(page, [site('sidebar-zones.png')], { ...rail, height: Math.min(rail.height, Math.ceil(last.y + last.height - rail.y) + 16) })
  } finally {
    await closeApp(app)
  }
})

test('generates the Files Problems screenshot', async () => {
  const { app, page } = await launchDemo({})
  try {
    const root = folder('acme-web')
    writeFileSync(join(root, 'package.json'), JSON.stringify({ name: 'acme-web', version: '1.4.0', private: true, scripts: { build: 'node check.cjs' } }), 'utf8')
    writeFileSync(join(root, 'check.cjs'), [
      "console.log(\"src/context/theme.tsx(24,50): error TS2322: Type 'Theme | null' is not assignable to type 'Theme'.\")",
      "console.log(\"src/components/Settings.tsx(8,7): error TS2741: Property 'label' is missing in type '{}' but required in type 'ThemeToggleProps'.\")",
      "console.log('src/lib/storage.ts(3,7): warning TS6133: KEY is declared but never used.')",
      ''
    ].join('\n'), 'utf8')
    await page.locator('.pane-title', { hasText: 'Add dark mode toggle' }).click()
    await page.locator('#files-button').click()
    await expect(page.locator('#files-view')).toBeVisible()
    for (const path of ['src', 'src/context', 'src/components']) await page.locator(`.files-row[data-path="${path}"]`).click()
    await page.locator('.files-row[data-path="src/context/theme.tsx"]').dblclick()
    await expect(page.locator('.files-editor:not([hidden]) .cm-content')).toContainText('ThemeProvider')
    await page.locator('#files-run-toggle').click()
    await expect(page.locator('#run-source')).toContainText('package.json')
    const commandId = await page.locator('#run-command').evaluate((node) => [...(node as HTMLSelectElement).options].find((option) => /build/i.test(option.textContent ?? ''))?.value)
    await page.locator('#run-command').selectOption(commandId!)
    await page.locator('#run-start').click()
    await expect(page.locator('#files-ptab-problems')).toHaveText('Problems 3', { timeout: 30_000 })
    await page.locator('#files-ptab-problems').click()
    await expect(page.locator('#files-problems-summary')).toHaveText('2 errors, 1 warning')
    await page.locator('.files-problem[data-path="src/context/theme.tsx"] .files-problem-open').click()
    await expect(page.locator('#files-status')).toContainText('Ln 24')
    await settle(page, 1000)
    await save(page, [site('files-problems.png'), docs('files-problems.png')], await boxOf(page, '#files-view'))
  } finally {
    await closeApp(app)
  }
})

test('generates the Remote Access page screenshot', async () => {
  const { app, page } = await launchDemo({}, { panes: false })
  try {
    const now = Date.now()
    const state = {
      status: 'available',
      enabled: true,
      url: 'https://quiet-river-1234.trycloudflare.com/dawsha/',
      message: 'Remote Access is on.',
      notice: null,
      devices: [{ id: 'd1', name: 'Pixel 9', pairedAt: now - 9 * 86_400_000, lastSeenAt: now - 40_000 }],
      pairing: { code: '482913', expiresAt: now + 5 * 60_000 },
      permissions: {
        allowedEmail: '',
        capabilities: { commands: true, answers: true, messages: true, sessions: false, fullOutput: false },
        autoReconnect: true,
        notifyLinkChange: true,
        approvalsNotify: true,
        approvalsOnlyWhenAway: false,
        approvalsAwayMinutes: 3,
        approvalsAllowConfigEdits: false
      },
      droppedAt: null,
      linkChangedAt: now - 3 * 3_600_000,
      roundTripMs: 84,
      checkedAt: now - 10_000,
      activity: [
        { id: 'a2', time: now - 11 * 60_000, device: 'Pixel 9', action: 'approved', session: 'Add dark mode toggle', detail: 'npm install' },
        { id: 'a3', time: now - 52 * 60_000, device: 'Pixel 9', action: 'paired', session: null, detail: '' }
      ]
    }
    await app.evaluate(({ ipcMain }, initial) => {
      const holder = globalThis as unknown as { __remote: unknown }
      holder.__remote = initial
      ipcMain.removeHandler('remote-access:get')
      ipcMain.handle('remote-access:get', () => holder.__remote)
      ipcMain.removeHandler('remote-access:verify')
      ipcMain.handle('remote-access:verify', () => ({ ok: true, state: holder.__remote }))
    }, state)
    await page.reload()
    await page.waitForSelector('html[data-ready="true"]')
    await page.locator('#settings-button').click()
    await page.locator('#settings-tab-remote').click()
    await expect(page.locator('.remote-qr')).toBeVisible()
    await expect(page.locator('#remote-status.ra-on')).toContainText('Your phone can reach this PC')
    await settle(page, 1200)
    await save(page, [site('remote-access.png')], { x: 252, y: 56, width: 836, height: 944 })
  } finally {
    await closeApp(app)
  }
})
