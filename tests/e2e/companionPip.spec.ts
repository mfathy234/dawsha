import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { bufferText, closeApp, createSandbox, launchApp } from './helpers'

const PET = { enabled: true, introSeen: true, defaultedOn: true }
const PROMPT = ['● Bash(npm test)', 'Do you want to proceed?', '1. Yes', '3. No, and tell Claude what to do differently', ''].join('\r\n')

test('Pip\'s menu lists its actions, pets, runs and stops the focus timer, and opens Customize', async () => {
  const sandbox = createSandbox({ settings: { companion: PET } })
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1280, height: 800 })
    const pet = page.locator('#companion')
    await expect(pet).toBeVisible()
    await pet.click()
    const labels = page.locator('.hx-menu-item .menu-label')
    await expect(labels).toHaveText(['Go to what needs me', 'Start a session', 'Recap my day', 'Focus timer 25 min', 'Pet Pip', 'Nap until something happens', 'Customize Pip…', 'Hide Pip'])
    await expect(page.locator('[data-menu-id="companion-needs"]')).toBeDisabled()

    await page.locator('[data-menu-id="companion-pet"]').click()
    await expect(page.locator('.companion-heart').first()).toBeAttached()

    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-focus"]').click()
    const timer = page.locator('#companion-timer')
    await expect(timer).toBeVisible()
    await expect(timer).toContainText(/Focus · 2[45]:\d\d/)
    await expect(timer.locator('.companion-timer-bar')).toBeVisible()
    await expect(pet).toHaveAttribute('data-mood', 'focused')
    await pet.click({ button: 'right' })
    await expect(page.locator('[data-menu-id="companion-focus"] .menu-label')).toHaveText('Stop the focus timer')
    await page.locator('[data-menu-id="companion-focus"]').click()
    await expect(timer).toBeHidden()

    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-recap"]').click()
    await expect(page.locator('#companion-note')).toContainText('Quiet so far')
    await expect(page.locator('#companion-note')).toContainText('Pets 1')

    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-nap"]').click()
    await expect(pet).toHaveAttribute('data-mood', 'sleeping')
    await pet.click({ button: 'right' })
    await expect(page.locator('[data-menu-id="companion-nap"] .menu-label')).toHaveText('Wake Pip up')
    await page.locator('[data-menu-id="companion-nap"]').click()
    await expect(pet).not.toHaveAttribute('data-mood', 'sleeping')

    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-customize"]').click()
    const dialog = page.locator('#companion-customize')
    await expect(dialog).toBeVisible()
    await dialog.locator('#pip-coat [data-value="sky"]').click()
    await expect(page.locator('#companion-layer')).toHaveAttribute('style', /--pet-body: #60a5fa/)
    await dialog.locator('#pip-opt-matchAccent').check()
    await expect(page.locator('#companion-layer')).toHaveAttribute('style', /--pet-body: #34d399/)
    await dialog.locator('#pip-opt-walks').uncheck()
    await dialog.locator('#pip-opt-quietHours').check()
    await expect(dialog.locator('#pip-quietFrom')).toBeEnabled()
    await page.locator('#companion-customize-done').click()
    await expect(dialog).toHaveCount(0)

    await pet.click({ button: 'right' })
    await page.locator('[data-menu-id="companion-hide"]').click()
    await expect(pet).toBeHidden()
  } finally {
    await closeApp(app)
  }
})

test('Pip walks to the session that needs you, asks the question and answers Allow', async () => {
  const sandbox = createSandbox({ settings: { companion: PET } })
  const fixture = join(sandbox.root, 'ask-agent.cjs')
  writeFileSync(fixture, `
const prompt = ${JSON.stringify(PROMPT)};
process.stdin.setRawMode(true);
process.stdout.write('Ready>');
process.stdin.on('data', data => {
  const text = data.toString();
  if (text === 'p') process.stdout.write(prompt);
  else if (text === '\\r' || text === '\\x1b') process.stdout.write('\\x1b[2J\\x1b[HAnswered');
});
`)
  const { app, page } = await launchApp(sandbox, { DAWSHA_CLAUDE_COMMAND: process.execPath, DAWSHA_CLAUDE_ARGS: JSON.stringify([fixture]) }, ['--new-session=smoke'])
  try {
    await page.setViewportSize({ width: 1280, height: 800 })
    await expect(page.locator('.pane')).toHaveCount(1)
    const id = (await page.locator('.pane').first().locator('.term-host').first().getAttribute('data-term-id'))!
    await expect.poll(() => bufferText(page, id)).toContain('Ready>')
    await page.evaluate(() => {
      document.hasFocus = () => false
      window.dispatchEvent(new Event('blur'))
    })
    await page.evaluate((termId) => window.gridApi.write(termId, 'p'), id)
    const note = page.locator('#companion-note[data-note="ask"]')
    await expect(note).toBeVisible({ timeout: 15_000 })
    await expect(note).toContainText('Run npm test?')
    await expect(page.locator('#companion')).toHaveAttribute('data-mood', 'waiting')
    await expect(page.locator('#companion-layer')).toHaveClass(/walking/)
    await expect(note.getByRole('button', { name: 'Open' })).toBeVisible()
    await note.getByRole('button', { name: 'Allow' }).click()
    await expect.poll(() => bufferText(page, id)).toContain('Answered')
    await expect(note).toBeHidden()
    await expect(page.locator('#companion-layer')).not.toHaveClass(/walking/)
  } finally {
    await closeApp(app)
  }
})
