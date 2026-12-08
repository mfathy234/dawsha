import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const savedPane = (projectId: string) => ({ projectId, activeIndex: 0, fontSize: 14,
  tabs: [{ agent: 'claude', label: 'Saved conversation', sessionId: 'saved-conversation' }] })

test('retains a missing restored folder, locates it, then resumes its saved conversation', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.userData, 'settings.json')
  const settings = JSON.parse(readFileSync(file, 'utf8'))
  writeFileSync(file, JSON.stringify({ ...settings, workspace: { focusedIndex: 0, panes: [savedPane('gone')] } }))
  const { app, page } = await launchApp(sandbox)
  try {
    const pane = page.locator('.pane')
    await expect(pane).toHaveCount(1)
    const notice = pane.locator('.missing-folder')
    await expect(notice).toBeVisible()
    await expect(notice).toContainText(join(sandbox.root, 'does-not-exist'))
    await expect(notice.getByRole('button', { name: 'Close', exact: true })).toBeVisible()
    const tabId = await pane.locator('.term-host.active').getAttribute('data-term-id')
    expect(tabId).toBeTruthy()
    expect(await page.evaluate(id => window.gridApi.listProcessActivity([id!]), tabId)).toEqual([])
    await app.evaluate(({ dialog }, folder) => {
      dialog.showOpenDialog = (async () => ({ canceled: false, filePaths: [folder] })) as typeof dialog.showOpenDialog
    }, sandbox.projectFolder)
    await notice.getByRole('button', { name: 'Choose folder' }).click()
    await expect(notice).toBeHidden()
    await expect.poll(async () => (await page.evaluate(id => window.gridApi.listProcessActivity([id!]), tabId)).length).toBeGreaterThan(0)
    await expect.poll(() => JSON.parse(readFileSync(file, 'utf8')).projects.find((project: { id: string }) => project.id === 'gone').folder).toBe(sandbox.projectFolder)
    await expect.poll(() => JSON.parse(readFileSync(file, 'utf8')).workspace.panes[0].tabs[0].sessionId).toBe('saved-conversation')
  } finally { await closeApp(app) }
})

test('restores an earlier layout from the command palette time list', async () => {
  const sandbox = createSandbox()
  writeFileSync(join(sandbox.userData, 'layout-snapshots.json'), JSON.stringify([
    { at: Date.now() - 60_000, workspace: { focusedIndex: 0, panes: [savedPane('smoke')] } }
  ]))
  const { app, page } = await launchApp(sandbox)
  try {
    await page.keyboard.press('Control+k')
    const palette = page.getByRole('dialog', { name: 'Command palette' })
    await palette.getByRole('combobox').fill('Restore an earlier layout')
    await page.keyboard.press('Enter')
    const history = page.getByRole('dialog', { name: 'Restore an earlier layout' })
    await expect(history).toBeVisible()
    await history.getByRole('button', { name: 'Restore' }).first().click()
    await expect(history).toHaveCount(0)
    await expect(page.locator('.pane')).toHaveCount(1)
  } finally { await closeApp(app) }
})
