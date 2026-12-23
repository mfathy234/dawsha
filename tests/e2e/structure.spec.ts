import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { APP_VERSION, closeApp, closeSettings, createSandbox, feedTerminal, launchApp, openMore, openSettings, type Sandbox } from './helpers'
import { editorOf } from './support/editorPage'

const SCREENS = 'test-results/screens'
const SHOTS = process.env.DAWSHA_SHOTS ?? ''
const NEW_IN_SMOKE = /^New (Claude|Codex) session in Smoke$/
const PROMPT = ['  npm run migrate -- --env dev', 'Do you want to run this command?', ' ❯ 1. Yes', '   2. No, and tell Claude what to do differently', ''].join('\r\n')
const fixture = readFileSync(join(__dirname, '../unit/fixtures/statusline-payload.json'), 'utf8')
const THEMES = [
  ['dark', undefined],
  ['light', 'dawsha-daylight']
] as const

async function shot(page: Page, name: string): Promise<void> {
  mkdirSync(SCREENS, { recursive: true })
  await page.screenshot({ path: join(SCREENS, `171-a-${name}.png`) })
  if (SHOTS) {
    mkdirSync(SHOTS, { recursive: true })
    await page.screenshot({ path: join(SHOTS, `171-a-${name}.png`) })
  }
}

function withTheme(sandbox: Sandbox, themeId?: string, extra: Record<string, unknown> = {}): void {
  const settings = { version: 2, lastSeenVersion: APP_VERSION, projects: [{ id: 'smoke', name: 'Smoke', folder: sandbox.projectFolder }], ...(themeId ? { theme: { id: themeId } } : {}), ...extra }
  writeFileSync(join(sandbox.userData, 'settings.json'), JSON.stringify(settings), 'utf8')
}

const cssVar = (page: Page, name: string): Promise<string> => page.evaluate((n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(), name)

const style = (page: Page, selector: string, props: string[]): Promise<Record<string, string>> =>
  page.locator(selector).first().evaluate((el, list) => {
    const cs = getComputedStyle(el)
    return Object.fromEntries(list.map((p) => [p, cs.getPropertyValue(p)]))
  }, props)

const rgb = (hex: string): string => {
  const n = Number.parseInt(hex.replace('#', ''), 16)
  return `rgb(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255})`
}

async function openThreePanes(page: Page): Promise<void> {
  for (let index = 0; index < 3; index += 1) {
    await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
    await expect(page.locator('.pane')).toHaveCount(index + 1, { timeout: 20_000 })
  }
}

async function needsYou(page: Page, index: number): Promise<void> {
  const pane = page.locator('.pane').nth(index)
  const termId = (await pane.locator('.term-host').first().getAttribute('data-term-id')) ?? ''
  await expect(async () => {
    await feedTerminal(page, termId, '\r\n' + PROMPT)
    await expect(pane).toHaveAttribute('data-state', 'needs', { timeout: 1500 })
  }).toPass({ timeout: 30_000 })
}

test('the surface ladder: dark tokens and the plane colours that paint', async () => {
  const sandbox = createSandbox()
  withTheme(sandbox, undefined)
  const { app, page } = await launchApp(sandbox)
  try {
    expect(await cssVar(page, '--canvas')).toBe('#121419')
    expect(await cssVar(page, '--chrome')).toBe('#16191f')
    expect(await cssVar(page, '--pane')).toBe('#1b1f26')
    expect(await cssVar(page, '--raised')).toBe('#20252d')
    expect(await cssVar(page, '--overlay')).toBe('#272d37')
    expect(await cssVar(page, '--well')).toBe('#0f1115')
    expect((await style(page, '.topbar', ['background-color']))['background-color']).toBe(rgb('#16191f'))
    expect((await style(page, '.sidebar', ['background-color']))['background-color']).toBe(rgb('#16191f'))
    expect((await style(page, 'body', ['background-color']))['background-color']).toBe(rgb('#121419'))
  } finally {
    await closeApp(app)
  }
})

test('nav: Board and other primary destinations, secondary pages in the brand menu', async () => {
  const sandbox = createSandbox()
  withTheme(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    const labels = await page.locator('.topbar-nav .btn').allTextContents()
    expect(labels.map((text) => text.replace(/\s+/g, ' ').trim())).toEqual(['Home', 'Board', 'Sessions', 'Missions', 'Files', 'Work', 'Skills', 'HTTP', 'Tools', 'Services'])
    await page.locator('#more-button').click()
    const items = await page.locator('.more-item').allTextContents()
    expect(items.map((text) => text.replace(/\s+/g, ' ').trim())).toEqual(expect.arrayContaining(['Projects', 'Usage', 'Agent tools']))
    expect(items).not.toEqual(expect.arrayContaining(['Work', 'Skills']))
    await expect(page.locator('#view-button')).toBeVisible()
    await page.keyboard.press('Escape')
    await openMore(page, 'usage')
    await expect(page.locator('#more-button')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('#more-button .app-title')).toHaveText('Dawsha')
    await page.locator('#sessions-button').click()
    await page.mouse.move(700, 500)
    // 1.16.5: the selected tab is a round pill filled with the accent; no underline.
    await expect.poll(async () => (await style(page, '#sessions-button', ['background-color']))['background-color']).toBe(rgb(await cssVar(page, '--accent')))
    expect((await style(page, '#sessions-button', ['border-top-left-radius']))['border-top-left-radius']).not.toBe('0px')
    const active = await style(page, '#sessions-button', ['font-weight', 'border-bottom-style', 'outline-style'])
    expect(Number(active['font-weight'])).toBe(500)
    expect(active['border-bottom-style']).toBe('none')
    expect(active['outline-style']).toBe('none')
  } finally {
    await closeApp(app)
  }
})

test('focus rings follow the keyboard: none on the nav after a mouse click, visible after Tab', async () => {
  const sandbox = createSandbox()
  withTheme(sandbox, undefined)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.locator('#missions-button').click()
    await page.locator('#sessions-button').click()
    const sessions = page.locator('#sessions-button')
    await expect(sessions).toHaveAttribute('aria-pressed', 'true')
    const clicked = await style(page, '#sessions-button', ['outline-style', 'box-shadow'])
    expect(clicked['outline-style']).toBe('none')
    expect(clicked['box-shadow']).not.toContain(rgb('#34d399'))
    // a keyboard ring left on the button must not survive the next mouse press
    await sessions.focus()
    await page.keyboard.press('Shift+Tab')
    await page.keyboard.press('Tab')
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.input)).toBe('keyboard')
    await sessions.click()
    expect((await style(page, '#sessions-button', ['outline-style']))['outline-style']).toBe('none')
    // keyboard use brings the ring back
    await page.keyboard.press('Tab')
    await expect.poll(() => page.evaluate(() => document.activeElement?.id)).toBe('missions-button')
    const ring = await style(page, '#missions-button', ['outline-style', 'outline-width'])
    expect(ring['outline-style']).toBe('solid')
    expect(ring['outline-width']).toBe('2px')
  } finally {
    await closeApp(app)
  }
})

for (const [mode, themeId] of THEMES) {
  test(`${mode}: focused pane ring, needs-you solid ring with the word, dimmed unfocused well`, async () => {
    test.setTimeout(120_000)
    const sandbox = createSandbox()
    withTheme(sandbox, themeId)
    const { app, page } = await launchApp(sandbox)
    try {
      await openThreePanes(page)
      await needsYou(page, 0)
      await page.locator('.pane').nth(2).locator('.pane-title').click()
      await page.mouse.move(700, 500)
      const needs = page.locator('.pane').nth(0)
      const focused = page.locator('.pane').nth(2)
      const idle = page.locator('.pane').nth(1)
      await expect(focused).toHaveClass(/focused/)

      const ring = await focused.evaluate((el) => ({ shadow: getComputedStyle(el).boxShadow, outline: getComputedStyle(el).outlineStyle }))
      expect(ring.outline).toBe('none')
      expect(ring.shadow).toContain(mode === 'dark' ? 'rgba(255, 255, 255, 0.24) 0px 0px 0px 1px' : 'rgba(24, 28, 40, 0.32) 0px 0px 0px 1px')
      const needsRing = await needs.evaluate((el) => ({ shadow: getComputedStyle(el).boxShadow, outline: getComputedStyle(el).outlineStyle }))
      expect(needsRing.outline).toBe('none')
      expect(needsRing.shadow).toContain(`${rgb(mode === 'dark' ? '#f08a3c' : '#c2620a')} 0px 0px 0px 1px`)
      await expect(needs.locator('.pane-header .state-pill-text')).toHaveText('Needs you')
      expect(await idle.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe('none')
      expect(await idle.evaluate((el) => getComputedStyle(el).boxShadow)).not.toContain('rgba(255, 255, 255, 0.24)')

      // 1.16.5: the focused pane header is the dark anchor (a gradient), the others stay plain.
      // 1.16.6: the focused header is one flat fill, no gradient; an idle header has no fill of its own.
      const headerFill = (pane: Locator) => pane.locator('.pane-header').evaluate((el) => ({ image: getComputedStyle(el).backgroundImage, color: getComputedStyle(el).backgroundColor }))
      const focusedFill = await headerFill(focused)
      expect(focusedFill.image).toBe('none')
      expect(focusedFill.color).not.toBe('rgba(0, 0, 0, 0)')
      expect((await headerFill(idle)).image).toBe('none')
      expect(await focused.locator('.pane-title').evaluate((el) => getComputedStyle(el).fontWeight)).toBe('600')
      expect(await idle.locator('.pane-title').evaluate((el) => getComputedStyle(el).fontWeight)).toBe('500')
      expect(await focused.locator('.pane-title').evaluate((el) => getComputedStyle(el, '::before').content)).toBe('none')

      const body = await focused.locator('.pane-body').evaluate((el) => ({ margin: getComputedStyle(el).marginLeft, radius: getComputedStyle(el).borderTopLeftRadius, bg: getComputedStyle(el).backgroundColor, seam: getComputedStyle(el).borderTopWidth }))
      expect(body.margin).toBe('0px')
      expect(body.radius).toBe('0px')
      expect(body.seam).toBe('1px')
      expect(body.bg).toBe(rgb(mode === 'dark' ? '#0f1115' : '#f1f4f8'))
      expect(await idle.locator('.pane-body').evaluate((el) => getComputedStyle(el, '::after').content)).toBe('none')
      expect(await idle.locator('.xterm-screen').first().evaluate((el) => getComputedStyle(el).opacity)).toBe(mode === 'dark' ? '0.94' : '1')
      expect(await focused.locator('.xterm-screen').first().evaluate((el) => getComputedStyle(el).opacity)).toBe('1')
      expect(await idle.locator('.pane-body').evaluate((el) => getComputedStyle(el).filter)).toBe('none')
      expect(await focused.locator('.pane-body').evaluate((el) => getComputedStyle(el).filter)).toBe('none')

      await shot(page, `${mode}-grid`)
    } finally {
      await closeApp(app)
    }
  })
}

test('light theme: the terminal is light by default, dark stays a theme choice', async () => {
  const sandbox = createSandbox()
  withTheme(sandbox, 'dawsha-daylight')
  const { app, page } = await launchApp(sandbox)
  try {
    await page.getByRole('button', { name: NEW_IN_SMOKE }).first().click()
    await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
    await expect(page.locator('.term-host.active')).toHaveAttribute('data-term-background', '#f1f4f8')
    expect(await page.locator('.term-host.active').evaluate((el) => getComputedStyle(el).backgroundColor)).toBe(rgb('#f1f4f8'))
    await page.locator('#settings-button').click()
    await page.locator('#settings-tab-appearance').click()
    await page.locator('#settings-theme-picker').click()
    await page.locator('#theme-dawsha-daylight-dark').click()
    await expect(page.locator('.term-host.active')).toHaveAttribute('data-term-background', '#16191f')
  } finally {
    await closeApp(app)
  }
})

function statusFiles(sandbox: Sandbox, fiveHour: number, week: number): void {
  const sessionId = 'sess-structure-1'
  const now = Date.now()
  writeFileSync(join(sandbox.sessionsDir, `${sessionId}.json`), JSON.stringify({ pid: process.pid, sessionId, cwd: sandbox.projectFolder, name: 'Structure', nameSource: 'user', status: 'idle', startedAt: now + 1000, updatedAt: now + 1000 }), 'utf8')
  const dir = join(sandbox.userData, 'status')
  mkdirSync(dir, { recursive: true })
  const payload = {
    ...JSON.parse(fixture),
    session_id: sessionId,
    rate_limits: {
      five_hour: { used_percentage: fiveHour, resets_at: Math.floor((Date.now() + 5 * 3_600_000) / 1000) },
      seven_day: { used_percentage: week, resets_at: Math.floor((Date.now() + 4 * 86_400_000) / 1000) }
    }
  }
  writeFileSync(join(dir, `${sessionId}.json`), JSON.stringify(payload), 'utf8')
}

test('batteries: a gauge per limit with its stage, and the percent takes the stage colour from amber up', async () => {
  const sandbox = createSandbox()
  withTheme(sandbox, undefined)
  const { app, page } = await launchApp(sandbox)
  try {
    // CI's window is 1024px wide, which would show the compact top bar.
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.getByRole('button', { name: NEW_IN_SMOKE }).first().click()
    await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
    await openSettings(page, 'notifications')
    await page.locator('#bridge-toggle').click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Edit ~/.claude/settings.json' }).click()
    await expect(page.locator('#bridge-toggle')).toBeChecked()
    await closeSettings(page)
    statusFiles(sandbox, 38, 74)
    const five = page.locator('#topbar-limits [data-limit="five_hour"]')
    const week = page.locator('#topbar-limits [data-limit="seven_day"]')
    await expect(five).toHaveAttribute('title', /38%/, { timeout: 15_000 })
    await expect(five).toHaveClass(/stage-ok/)
    await expect(week).toHaveClass(/stage-ok/)
    await expect(page.locator('.topbar-limits .limit-ring')).toHaveCount(2)
    await expect(five.locator('.ring-text')).toHaveText('5h')
    await expect(week.locator('.ring-text')).toHaveText('W')
    await shot(page, 'dark-topbar-rings')
    statusFiles(sandbox, 85, 97)
    await expect(five).toHaveClass(/stage-warn/, { timeout: 15_000 })
    expect(await five.locator('.ring-arc').evaluate((el) => getComputedStyle(el).stroke)).toBe(rgb('#ffa54f'))
    await expect(week).toHaveClass(/stage-danger/)
  } finally {
    await closeApp(app)
  }
})

const git = (cwd: string, ...args: string[]): void => {
  execFileSync('git', ['-c', 'core.autocrlf=false', '-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid', ...args], { cwd, stdio: 'ignore' })
}
function seedRepo(sandbox: Sandbox): void {
  const repo = sandbox.projectFolder
  mkdirSync(join(repo, 'src'), { recursive: true })
  git(repo, 'init', '-q', '-b', 'main')
  writeFileSync(join(repo, 'src', 'theme.ts'), 'export type Theme = "light" | "dark"\n\nexport function readStored(): Theme {\n  return "dark"\n}\n')
  writeFileSync(join(repo, 'README.md'), 'hello\n')
  git(repo, 'add', '.')
  git(repo, 'commit', '-q', '-m', 'first')
}

for (const [mode, themeId] of THEMES) {
  test(`${mode}: board, settings, Files, Missions and a menu`, async () => {
    test.setTimeout(120_000)
    const sandbox = createSandbox()
    withTheme(sandbox, themeId)
    seedRepo(sandbox)
    const { app, page } = await launchApp(sandbox)
    try {
      await openThreePanes(page)
      await needsYou(page, 0)
      await page.locator('#layout-board').click()
      await expect(page.locator('.board-view')).toBeVisible()
      const card = page.locator('.board-card.attention').first()
      await expect(card).toBeVisible()
      expect(await card.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe('solid')
      expect(await page.locator('.board-col').first().evaluate((el) => getComputedStyle(el).backgroundColor)).not.toBe('rgba(0, 0, 0, 0)')
      await shot(page, `${mode}-board`)
      await page.locator('#layout-grid').click()

      await openSettings(page, 'general')
      // Settings sits on the app's own background: neither the rail nor the page paints a second shade.
      const nav = await style(page, '.settings-rail', ['background-color'])
      expect(nav['background-color']).toBe('rgba(0, 0, 0, 0)')
      expect((await style(page, '.settings-view', ['background-color']))['background-color']).toBe('rgba(0, 0, 0, 0)')
      expect(await page.getByRole('switch').first().evaluate((el) => getComputedStyle(el).width)).toBe('38px')
      await shot(page, `${mode}-settings`)
      await page.locator('#settings-button').click()

      await page.locator('#files-button').click()
      await expect(page.locator('#files-view')).toBeVisible()
      await page.locator('.files-row[data-path="src"]').click()
      await page.locator('.files-row[data-path="src/theme.ts"]').click()
      await expect(editorOf(page).content).toContainText('readStored')
      await shot(page, `${mode}-files`)
      await page.locator('#files-button').click()

      await page.locator('#missions-button').click()
      await expect(page.locator('.missions')).toBeVisible()
      await shot(page, `${mode}-missions`)
      await page.locator('#sessions-button').click()

      await page.locator('#more-button').click()
      await expect(page.locator('.more-item').first()).toBeVisible()
      await page.waitForTimeout(250)
      await shot(page, `${mode}-popover-more`)
      await page.keyboard.press('Escape')
    } finally {
      await closeApp(app)
    }
  })
}
