import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { bufferText, closeApp, closeSettings, createSandbox, launchApp, lineText } from './helpers'

const CLI = resolve(__dirname, '../../build/dawsha-cli.cjs')

/** An "agent" that runs `dawsha agent list` from its own pane each time L is typed, and prints what the command answered. */
async function agentPane() {
  const sandbox = createSandbox()
  const codex = join(sandbox.root, 'codex-agent.cjs')
  writeFileSync(codex, "process.stdin.setRawMode(true); process.stdout.write('> '); setInterval(() => {}, 60000)")
  const fixture = join(sandbox.root, 'control-agent.cjs')
  writeFileSync(fixture, [
    "const { execFile } = require('node:child_process')",
    'process.stdin.setRawMode(true)',
    "process.stdout.write('Ready>')",
    "process.stdin.on('data', (d) => {",
    "  const command = { L: ['list'], S: ['start', 'codex', '--no-focus'] }[String(d)]",
    '  if (!command) return',
    `  execFile(process.execPath, [${JSON.stringify(CLI)}, 'agent', ...command], { env: process.env }, (error, stdout) => {`,
    "    process.stdout.write('\\r\\nLIST:' + stdout.trim() + ':END\\r\\n')",
    '  })',
    '})',
    "process.stdout.write('\\r\\nENV:' + process.env.DAWSHA_ENV + ':' + (process.env.DAWSHA_PANE_TOKEN ? 'token' : 'no-token') + ':END\\r\\n')",
    'setInterval(() => {}, 60000)'
  ].join('\n'))
  const launched = await launchApp(sandbox, { DAWSHA_CLAUDE_COMMAND: process.execPath, DAWSHA_CLAUDE_ARGS: JSON.stringify([fixture]), DAWSHA_CODEX_COMMAND: process.execPath, DAWSHA_CODEX_ARGS: JSON.stringify([codex]) })
  await launched.page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
  const id = (await launched.page.locator('.term-host.active').getAttribute('data-term-id'))!
  await expect.poll(() => bufferText(launched.page, id)).toContain('Ready>')
  return { ...launched, id }
}

async function enableControl(page: Page): Promise<void> {
  await page.keyboard.press('Control+,')
  await page.getByRole('tab', { name: 'Agent status', exact: true }).click()
  const control = page.getByRole('region', { name: 'Agents controlling Dawsha' })
  await control.getByRole('button', { name: 'Turn on…' }).click()
  await page.getByRole('alertdialog', { name: 'Let agents control Dawsha?' }).getByRole('button', { name: 'Turn on agent control' }).click()
  await expect(control).toContainText('On')
  await closeSettings(page)
}

test('an agent pane gets the Dawsha variables, and dawsha agent list answers only once agent control is on', async () => {
  const { app, page, id } = await agentPane()
  try {
    await expect.poll(() => bufferText(page, id)).toContain('ENV:1:token:END')

    await page.locator('.term-host.active').click()
    await page.keyboard.type('L')
    await expect.poll(() => bufferText(page, id)).toContain('"code":"agent_control_off"')
    expect(await bufferText(page, id)).toContain('Settings > Agent status')

    await enableControl(page)

    await page.locator('.term-host.active').click()
    await page.keyboard.type('L')
    await expect.poll(() => bufferText(page, id)).toContain('"ok":true')
    const text = await bufferText(page, id)
    expect(text).toContain('"agent":"claude"')
    expect(text).toContain('"self":true')
  } finally { await closeApp(app) }
})

test('opening a pane asks in the asking pane; Allow once opens it with an opened-by chip and Esc denies', async () => {
  const { app, page, id } = await agentPane()
  try {
    await enableControl(page)
    await page.locator('.term-host.active').click()
    await page.keyboard.type('S')
    const banner = page.locator('.agent-request:not([hidden])')
    await expect(banner).toBeVisible()
    await expect(banner).toContainText('wants to open a new Codex pane')
    await banner.getByRole('button', { name: 'Allow once' }).click()
    await expect.poll(() => bufferText(page, id)).toContain('"ok":true')
    await expect(page.locator('.pane')).toHaveCount(2)
    await expect(page.locator('.chip-opened:not([hidden])')).toContainText('opened by')
    await expect(page.locator('.toast').first()).toContainText('opened a Codex pane')

    await page.locator('.pane').first().locator('.term-host.active').click()
    await page.keyboard.type('S')
    await expect(banner).toBeVisible()
    await banner.locator('[data-deny]').focus()
    await page.keyboard.press('Escape')
    await expect.poll(() => lineText(page, id)).toContain('approval_denied')
    await expect(page.locator('.pane')).toHaveCount(2)
  } finally { await closeApp(app) }
})
