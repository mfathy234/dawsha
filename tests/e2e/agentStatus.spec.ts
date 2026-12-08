import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { bufferText, closeApp, createSandbox, feedTerminal, launchApp } from './helpers'

async function statusApp(overrides?: unknown) {
  const sandbox = createSandbox()
  if (overrides) writeFileSync(join(sandbox.userData, 'agent-rules.json'), JSON.stringify(overrides))
  const fixture = join(sandbox.root, 'status-agent.cjs')
  writeFileSync(fixture, "process.stdin.setRawMode(true); process.stdout.write('Ready>'); setInterval(() => {}, 60000);")
  const launched = await launchApp(sandbox, { DAWSHA_CLAUDE_COMMAND: process.execPath, DAWSHA_CLAUDE_ARGS: JSON.stringify([fixture]) })
  await launched.page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
  const id = (await launched.page.locator('.term-host.active').getAttribute('data-term-id'))!
  await expect.poll(() => bufferText(launched.page, id)).toContain('Ready>')
  return { ...launched, sandbox, id }
}

test('a title spinner holds Working and its Agent status setting applies immediately', async () => {
  const { app, page, id, sandbox } = await statusApp()
  try {
    await feedTerminal(page, id, '\x1b]0;◐ Thinking\x07')
    await expect(page.locator('.pane')).toHaveAttribute('data-state', 'working')
    await page.waitForTimeout(3500)
    await expect(page.locator('.pane')).toHaveAttribute('data-state', 'working')
    await feedTerminal(page, id, '\x1b]0;Dawsha\x07')
    await expect(page.locator('.pane')).not.toHaveAttribute('data-state', 'working')
    await feedTerminal(page, id, '\x1b]0;⠋ Thinking\x07')
    await expect(page.locator('.pane')).toHaveAttribute('data-state', 'working')
    await page.keyboard.press('Control+,')
    await page.getByRole('tab', { name: 'Agent status', exact: true }).click()
    const spinner = page.getByRole('switch', { name: "Use the agent's title spinner to tell when it is working", exact: true })
    await expect(spinner).toHaveAttribute('aria-checked', 'true')
    await spinner.click()
    await expect(spinner).toHaveAttribute('aria-checked', 'false')
    await expect.poll(() => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8')).agentStatus.titleSpinner).toBe(false)
    await page.keyboard.press('Escape')
    await expect(page.locator('.pane')).not.toHaveAttribute('data-state', 'working')
  } finally { await closeApp(app) }
})

test('validated local rules cross main IPC and drive live screen activity', async () => {
  const { app, page, id } = await statusApp({ rules: [{ agent: 'claude', id: 'local_working', state: 'working', priority: 2000,
    region: 'bottomLines(3)', matchers: [{ contains: 'LOCAL BUSY' }] }] })
  try {
    await feedTerminal(page, id, '\x1b[2J\x1b[HLOCAL BUSY')
    await expect(page.locator('.pane')).toHaveAttribute('data-state', 'working')
    await feedTerminal(page, id, '\x1b[2J\x1b[HReady>')
    await expect(page.locator('.pane')).not.toHaveAttribute('data-state', 'working')
  } finally { await closeApp(app) }
})
