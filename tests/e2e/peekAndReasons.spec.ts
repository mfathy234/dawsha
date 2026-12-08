import { existsSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { bufferText, closeApp, createSandbox, feedTerminal, launchApp } from './helpers'

const PROMPT = ['Bash command', '  ls -la', 'Do you want to proceed?', '❯ 1. Yes', "  2. Yes, and don't ask again for ls commands", '  3. No, and tell Claude what to do differently (esc)'].join('\r\n')

async function peekApp() {
  const sandbox = createSandbox()
  const fixture = join(sandbox.root, 'peek-agent.cjs')
  writeFileSync(join(sandbox.root, 'prompt.json'), JSON.stringify(PROMPT))
  writeFileSync(fixture, [
    "const prompt = require('./prompt.json')",
    'process.stdin.setRawMode(true)',
    "process.stdout.write('Ready>')",
    "process.stdin.on('data', (d) => process.stdout.write(String(d) === 'P' ? '\\r\\n' + prompt + '\\r\\n' : 'GOT:' + d))",
    'setInterval(() => {}, 60000)'
  ].join('\n'))
  const launched = await launchApp(sandbox, { DAWSHA_CLAUDE_COMMAND: process.execPath, DAWSHA_CLAUDE_ARGS: JSON.stringify([fixture]) })
  await launched.page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
  const id = (await launched.page.locator('.term-host.active').getAttribute('data-term-id'))!
  await expect.poll(() => bufferText(launched.page, id)).toContain('Ready>')
  return { ...launched, sandbox, id }
}

test('the peek drawer shows the live terminal, answers with a quick button and closes with Esc', async () => {
  const { app, page, id } = await peekApp()
  try {
    await page.keyboard.press('Control+,')
    await page.locator('.kept-session-row .sess-row').first().click()
    const drawer = page.getByRole('dialog', { name: /^Peek at/ })
    await expect(drawer).toBeVisible()
    await expect(drawer.locator('.term-host')).toHaveCount(1)
    await drawer.locator('.term-host').click()
    await page.keyboard.type('P')
    await expect(drawer.getByRole('button', { name: 'Keep as pane' })).toBeVisible()
    await drawer.getByRole('button', { name: /^1 Yes/ }).click()
    await expect.poll(() => bufferText(page, id)).toContain('GOT:1')
    await page.keyboard.press('Escape')
    await expect(drawer).toHaveCount(0)
    await expect(page.locator('.term-host')).toHaveCount(1)
  } finally { await closeApp(app) }
})

test('the state badge explains why a pane is Working and This is wrong creates the rules file', async () => {
  const { app, page, id, sandbox } = await peekApp()
  try {
    await feedTerminal(page, id, ']0;⠋ Thinking')
    await expect(page.locator('.pane')).toHaveAttribute('data-state', 'working')
    await page.locator('.pane-state').click()
    const pop = page.getByRole('dialog', { name: 'Why Working?' })
    await expect(pop).toBeVisible()
    await expect(pop).toContainText('Title spinner')
    expect(existsSync(join(sandbox.userData, 'agent-rules.json'))).toBe(false)
    await pop.getByRole('button', { name: 'This is wrong' }).click()
    await expect.poll(() => existsSync(join(sandbox.userData, 'agent-rules.json'))).toBe(true)
  } finally { await closeApp(app) }
})

test('Agent status groups switches by goal and agent control asks before turning on', async () => {
  const { app, page } = await peekApp()
  try {
    await page.keyboard.press('Control+,')
    await page.getByRole('tab', { name: 'Agent status', exact: true }).click()
    await expect(page.getByRole('region', { name: 'What agents are doing' })).toBeVisible()
    await expect(page.getByRole('region', { name: 'Detection rules' })).toBeVisible()
    await expect(page.getByRole('switch', { name: 'Peek at agents instead of switching layout' })).toHaveAttribute('aria-checked', 'true')
    const control = page.getByRole('region', { name: 'Agents controlling Dawsha' })
    await control.getByRole('button', { name: 'Turn on…' }).click()
    const dialog = page.getByRole('alertdialog', { name: 'Let agents control Dawsha?' })
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(control).toContainText('Off')
    await control.getByRole('button', { name: 'Turn on…' }).click()
    await dialog.getByRole('button', { name: 'Turn on agent control' }).click()
    await expect(control).toContainText('On')
    await expect(control.getByRole('switch', { name: 'Ask me before an agent opens a pane' })).toHaveAttribute('aria-checked', 'true')
    await expect(control.getByRole('switch', { name: 'Ask me before an agent types into another agent' })).toHaveAttribute('aria-checked', 'true')
    await expect(control.getByRole('button', { name: 'Claude' })).toHaveAttribute('aria-pressed', 'true')
    await expect(control.getByRole('button', { name: 'Gemini' })).toHaveAttribute('aria-pressed', 'false')
    await expect(control.getByRole('button', { name: 'Install skill' })).toBeVisible()
    await control.getByRole('button', { name: 'Turn off agent control' }).click()
    await expect(control).toContainText('Off')
  } finally { await closeApp(app) }
})
