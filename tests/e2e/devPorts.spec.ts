import { spawn, type ChildProcess } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { CLASSIC_HOME, closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

const SESSION_ID = '55555555-6666-4777-8888-999999999999'

async function freePort(): Promise<number> {
  for (let attempt = 0; attempt < 50; attempt++) {
    const port = 20000 + Math.floor(Math.random() * 20000)
    const free = await new Promise<boolean>(resolve => {
      const server = createServer()
      server.once('error', () => resolve(false))
      server.listen(port, '127.0.0.1', () => server.close(() => resolve(true)))
    })
    if (free) return port
  }
  throw new Error('No free port found')
}

const reachable = (port: number): Promise<boolean> => fetch(`http://127.0.0.1:${port}`).then(() => true, () => false)

function seedSession(sandbox: Sandbox): void {
  const dir = join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'))
  mkdirSync(dir, { recursive: true })
  const records = [{ type: 'user', timestamp: new Date().toISOString(), message: { content: 'Start the server' } }, { type: 'ai-title', aiTitle: 'Start the server' }]
  writeFileSync(join(dir, `${SESSION_ID}.jsonl`), records.map(record => JSON.stringify(record)).join('\n') + '\n')
  const file = join(sandbox.userData, 'settings.json')
  writeFileSync(file, JSON.stringify({ ...JSON.parse(readFileSync(file, 'utf8')), appearance: { panes: 'quiet', frame: 'sidebar', tone: 'warm' } }), 'utf8')
}

/** No row's text wraps past its line, and nothing pushes the list wider than its box. */
async function expectRowsFit(rows: Locator): Promise<void> {
  const problems = await rows.evaluateAll(items => items.flatMap(row => {
    const out: string[] = []
    if (row.scrollWidth > row.clientWidth + 1) out.push(`row overflows ${row.scrollWidth} > ${row.clientWidth}`)
    for (const part of ['.dp-meta', '.dp-cmd', '.dp-url']) {
      const el = row.querySelector<HTMLElement>(part)
      if (el && el.getBoundingClientRect().height > 22) out.push(`${part} is ${el.getBoundingClientRect().height}px tall`)
    }
    const url = row.querySelector<HTMLElement>('.dp-url')
    const colon = row.querySelector<HTMLElement>('.dp-colon')
    if (!url || !colon || !/^:\d+$/.test(colon.textContent ?? '') || colon.getBoundingClientRect().right > url.getBoundingClientRect().right + 1) out.push(`the port is cut off the address: url ${JSON.stringify(url?.getBoundingClientRect())} colon ${JSON.stringify(colon?.getBoundingClientRect())} row ${row.clientWidth}`)
    return out
  }))
  expect(problems).toEqual([])
}

/** The wide row has a Stop… button; narrower rows keep it in the actions menu. */
async function chooseStop(page: Page, row: Locator, port: number): Promise<void> {
  await row.hover()
  const wide = row.getByRole('button', { name: /^Stop/ })
  if (await wide.isVisible()) return wide.click()
  await row.getByRole('button', { name: `Actions for port ${port}` }).click()
  await page.getByRole('menuitem', { name: /^Stop node/ }).click()
}

test('Dev ports lists servers on Home and in the session, and Stop asks first', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox({ settings: { homeLayout: CLASSIC_HOME } })
  seedSession(sandbox)
  const script = join(sandbox.root, 'server.js')
  writeFileSync(script, "require('http').createServer((q, r) => r.end('ok')).listen(Number(process.argv[2]), '127.0.0.1')\n")
  const outsidePort = await freePort()
  const insidePort = await freePort()
  const outside: ChildProcess = spawn(process.execPath, [script, String(outsidePort)], { stdio: 'ignore', windowsHide: true })
  const { app, page } = await launchApp(sandbox, { DAWSHA_HOME_ON_START: '0' })
  try {
    await expect.poll(() => reachable(outsidePort), { timeout: 15_000 }).toBe(true)

    await page.keyboard.press('Control+Shift+R')
    await expect(page.locator('.rp-row')).toHaveCount(1)
    await page.keyboard.press('Enter')
    await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
    await page.locator('.term-host.active .xterm-helper-textarea').focus()
    await page.keyboard.type(`"${process.execPath}" "${script}" ${insidePort}`)
    await page.keyboard.press('Enter')
    await expect.poll(() => reachable(insidePort), { timeout: 20_000 }).toBe(true)

    // In this chat: only this session's server, in the narrow side panel layout.
    await page.keyboard.press('Control+Alt+i')
    const card = page.locator('.side-panel [data-inv-card="ports"]')
    const mine = card.locator(`.dp-row[data-port="${insidePort}"]`)
    await expect(mine).toBeVisible({ timeout: 30_000 })
    await expect(card.locator(`.dp-row[data-port="${outsidePort}"]`)).toHaveCount(0)
    await expect(mine.locator('.dp-meta')).toContainText('node')
    await expectRowsFit(card.locator('.dp-row'))

    // Home: both servers, grouped by who started them.
    await page.locator('#home-button').click()
    const widget = page.locator('.home-card[data-widget="ports"]')
    await widget.scrollIntoViewIfNeeded()
    const theirs = widget.locator(`.dp-row[data-port="${outsidePort}"]`)
    const ours = widget.locator(`.dp-row[data-port="${insidePort}"]`)
    await expect(theirs).toBeVisible({ timeout: 30_000 })
    await expect(ours).toBeVisible()
    await expect(theirs.locator('.dp-meta')).toContainText('Outside Dawsha')
    await expect(ours.locator('.dp-meta')).not.toContainText('Outside Dawsha')
    await expect(theirs.locator('.dp-url')).toHaveText(`localhost:${outsidePort}`)
    await expectRowsFit(widget.locator('.dp-row'))

    // Narrowest size of the widget: still one line of details, nothing cut off the side.
    await page.getByRole('button', { name: 'Customize' }).click()
    const handle = widget.locator('.home-handle')
    for (let step = 0; step < 12; step++) await handle.press('Shift+ArrowLeft')
    await expect(widget).toHaveAttribute('data-w', '3')
    await expectRowsFit(widget.locator('.dp-row'))
    for (const row of await widget.locator('.dp-row').all()) {
      const fit = await row.locator('.dp-url').evaluate(el => ({ text: el.textContent ?? '', wide: el.scrollWidth > el.clientWidth + 1, label: el.getAttribute('aria-label') ?? '' }))
      expect(fit.wide, `address "${fit.text}" is cut off`).toBe(false)
      expect(fit.text).toMatch(/^(localhost)?:\d+$/)
      expect(fit.label).toMatch(/^Open http:\/\/localhost:\d+$/)
    }
    const head = widget.locator('.home-card-head')
    const titleFit = await head.locator('.home-card-title').evaluate(el => el.scrollWidth <= el.clientWidth + 1)
    expect(titleFit, 'the card title is clipped').toBe(true)
    await page.getByRole('button', { name: 'Done', exact: true }).click()
    expect(await head.locator('.home-card-title').evaluate(el => el.scrollWidth <= el.clientWidth + 1), 'the card title is clipped').toBe(true)
    await expect(head.getByRole('button', { name: 'Refresh' })).toBeVisible()
    await expect(head.locator('.hw-tool-label')).toBeHidden()

    // Stop asks first; cancel keeps the server running.
    await chooseStop(page, theirs, outsidePort)
    const dialog = page.getByRole('alertdialog')
    await expect(dialog).toContainText(`Stop node on port ${outsidePort}?`)
    await expect(dialog).toContainText('Dawsha did not start this process')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(dialog).toHaveCount(0)
    expect(await reachable(outsidePort)).toBe(true)

    await chooseStop(page, theirs, outsidePort)
    await expect(page.getByRole('alertdialog').getByRole('button', { name: `Stop node on :${outsidePort}` })).toBeVisible()
    await page.getByRole('alertdialog').getByRole('button', { name: `Stop node on :${outsidePort}` }).click()
    await expect.poll(() => reachable(outsidePort), { timeout: 20_000 }).toBe(false)
    await expect(theirs).toHaveCount(0, { timeout: 20_000 })
    expect(await reachable(insidePort)).toBe(true)
  } finally {
    outside.kill()
    await closeApp(app)
  }
})

