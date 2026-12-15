import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'
import { editorOf } from './support/editorPage'
import { openView } from './support/rail'

const git = (cwd: string, ...args: string[]): string =>
  execFileSync('git', ['-c', 'core.autocrlf=false', '-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid', ...args], { cwd, encoding: 'utf8' }).trim()

const A_TS = 'export const one = 1\nexport function run() {\n  return one\n}\n'
const editor = (page: Page) => editorOf(page).content
const diskText = (repo: string, rel: string): string => readFileSync(join(repo, ...rel.split('/')), 'utf8')

function makeRepo(sandbox: Sandbox): string {
  const repo = sandbox.projectFolder
  mkdirSync(join(repo, 'src'), { recursive: true })
  git(repo, 'init', '-q', '-b', 'main')
  writeFileSync(join(repo, 'src', 'a.ts'), A_TS)
  git(repo, 'add', '.')
  git(repo, 'commit', '-q', '-m', 'first')
  return repo
}

async function openHistoryTab(page: Page): Promise<void> {
  await openView(page, 'history')
  await expect(page.locator('#files-history')).toBeVisible()
}

async function expectInViewport(page: Page, selectors: string[]): Promise<void> {
  const size = page.viewportSize()!
  for (const selector of selectors) {
    const box = await page.locator(selector).boundingBox()
    expect(box, selector).not.toBeNull()
    expect(box!.y, selector).toBeGreaterThanOrEqual(0)
    expect(box!.y + box!.height, selector).toBeLessThanOrEqual(size.height)
    expect(box!.x + box!.width, selector).toBeLessThanOrEqual(size.width)
  }
}

async function openA(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1024, height: 728 })
  await page.locator('#files-button').click()
  await expect(page.locator('#files-view')).toBeVisible()
  await page.locator('.files-row[data-path="src"]').click()
  await page.locator('.files-row[data-path="src/a.ts"]').click()
  await expect(editor(page)).toContainText('export function run')
}

test('History keeps each save, shows what changed since a version and restores it after a confirm that names the file', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openA(page)
    await editor(page).click()
    await page.keyboard.press('Control+End')
    await page.keyboard.type('// first edit')
    await page.keyboard.press('Control+s')
    await expect.poll(() => diskText(repo, 'src/a.ts')).toContain('// first edit')
    await page.keyboard.type(' and more')
    await page.keyboard.press('Control+s')
    await expect.poll(() => diskText(repo, 'src/a.ts')).toContain('and more')

    await openHistoryTab(page)
    await expect(page.locator('#files-history')).toBeVisible()
    await expect(page.locator('#files-history-file')).toHaveText('a.ts')
    const saved = page.locator('.files-history-item[data-source="you"]')
    await expect(saved).toHaveCount(2)
    await expect(page.locator('.files-history-item[data-source="git"]')).toHaveCount(1)
    await expect(page.locator('#files-history-filter')).toContainText('a.ts · all sources')
    await page.locator('#files-history-now').click()
    await expect(page.locator('#files-history-view')).toContainText('Pick an earlier entry to see what changed since then.')
    await page.locator('#files-history-close').click()
    await expect(page.locator('#files-history-view')).toBeHidden()
    await page.locator('#files-history-filter').click()
    await page.getByRole('menuitem', { name: 'Git' }).click()
    await expect(page.locator('.files-history-item[data-source="you"]')).toHaveCount(0)
    await expect(page.locator('.files-history-item[data-source="git"]')).toHaveCount(1)
    await page.locator('#files-history-filter').click()
    await page.getByRole('menuitem', { name: 'All sources' }).click()
    await expect(saved).toHaveCount(2)

    await saved.nth(1).click()
    await expect(page.locator('#files-history-diff')).toContainText('and more')
    await expect(page.locator('.files-history-line.del')).toContainText('// first edit')
    await expect(page.locator('#files-history-view')).toBeVisible()
    for (const [width, height] of [[1440, 900], [1024, 728]]) {
      await page.setViewportSize({ width, height })
      await expectInViewport(page, ['#files-history-restore', '#files-history-compare', '#files-history-close'])
    }
    await page.locator('#files-history-compare').click()
    await expect(page.getByRole('menuitem', { name: /^Now/ })).toBeVisible()
    await page.keyboard.press('Escape')

    await page.locator('#files-history-restore').click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText('a.ts')
    await expect(confirm.getByRole('button', { name: /Restore a\.ts to/ })).toBeVisible()
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    expect(diskText(repo, 'src/a.ts')).toContain('and more')

    await page.locator('#files-history-restore').click()
    await page.getByRole('alertdialog').getByRole('button', { name: /Restore a\.ts to/ }).click()
    await expect.poll(() => diskText(repo, 'src/a.ts')).toBe(`${A_TS}// first edit`)
    await expect(editor(page)).toContainText('// first edit')
    expect(await editor(page).textContent()).not.toContain('and more')
    await expect(page.locator('.files-tab.active')).not.toHaveClass(/dirty/)
    await expect(page.locator('.files-history-item[data-source="buffer"], .files-history-item[data-source="you"]').first()).toBeVisible()
  } finally { await closeApp(app) }
})

test('A file changed on disk while it has unsaved edits opens a three-way merge that blocks saving until every conflict is chosen', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openA(page)
    await editor(page).click()
    await page.keyboard.press('Control+Home')
    await page.keyboard.type('// mine ')
    await expect(page.locator('.files-tab.active')).toHaveClass(/dirty/)
    writeFileSync(join(repo, 'src', 'a.ts'), A_TS.replace('one = 1', 'one = 2'))
    await expect(page.locator('#files-conflict')).toBeVisible({ timeout: 10_000 })
    await expect(page.locator('#files-merge')).toBeVisible()
    await page.locator('#files-merge').click()

    const dialog = page.getByRole('region', { name: 'Merge a.ts' })
    await expect(dialog).toContainText('a.ts changed on disk while you had unsaved edits')
    await expect(dialog.locator('[data-conflict]')).toHaveCount(1)
    await expect(dialog.locator('#files-merge-count')).toHaveText('0 of 1 resolved')
    await expect(dialog.locator('#files-merge-complete')).toBeDisabled()
    await expect(dialog.locator('#files-merge-result')).toHaveValue(/<<<<<<< mine/)
    for (const [width, height] of [[1440, 900], [1024, 728]]) {
      await page.setViewportSize({ width, height })
      await expectInViewport(page, ['#files-merge-complete', '#files-merge-edit', '#files-merge-cancel', '#files-merge-all-mine'])
    }

    await dialog.locator('[data-resolve="0:both"]').click()
    await expect(dialog.locator('#files-merge-count')).toHaveText('1 of 1 resolved')
    await expect(dialog.locator('#files-merge-complete')).toBeEnabled()
    await expect(dialog.locator('#files-merge-result')).toHaveValue(/\/\/ mine export const one = 1\nexport const one = 2/)
    await dialog.locator('#files-merge-complete').click()

    await expect(page.locator('#files-conflict')).toBeHidden()
    await expect(page.locator('#files-merge-view')).toBeHidden()
    await expect(page.locator('.files-tab.active')).toHaveClass(/dirty/)
    await editor(page).click()
    await page.keyboard.press('Control+s')
    await expect.poll(() => diskText(repo, 'src/a.ts')).toContain('// mine export const one = 1\nexport const one = 2')
    await expect(page.locator('.files-tab.active')).not.toHaveClass(/dirty/)

    await openHistoryTab(page)
    await expect(page.locator('.files-history-item[data-source="buffer"]')).toHaveCount(1)
    await expect(page.locator('.files-history-item[data-source="disk"]')).toHaveCount(1)
  } finally { await closeApp(app) }
})

test('Cancelling the merge writes nothing and Edit by hand allows a result without markers', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openA(page)
    await editor(page).click()
    await page.keyboard.press('Control+Home')
    await page.keyboard.type('// mine ')
    writeFileSync(join(repo, 'src', 'a.ts'), A_TS.replace('one = 1', 'one = 2'))
    await expect(page.locator('#files-conflict')).toBeVisible({ timeout: 10_000 })
    await page.locator('#files-merge').click()
    const dialog = page.getByRole('region', { name: 'Merge a.ts' })
    await expect(page.locator('.files-stage-overlay #files-merge-view')).toBeVisible()
    await dialog.locator('#files-merge-cancel').click()
    await expect(dialog).toBeHidden()
    expect(diskText(repo, 'src/a.ts')).toContain('one = 2')
    await expect(page.locator('#files-conflict')).toBeVisible()

    await page.locator('#files-merge').click()
    await dialog.locator('#files-merge-edit').click()
    await expect(dialog.locator('#files-merge-complete')).toBeDisabled()
    await dialog.locator('#files-merge-result').fill('export const hand = 3\n')
    await expect(dialog.locator('#files-merge-complete')).toBeEnabled()
    await dialog.locator('#files-merge-complete').click()
    await editor(page).click()
    await page.keyboard.press('Control+s')
    await expect.poll(() => diskText(repo, 'src/a.ts')).toBe('export const hand = 3\n')
  } finally { await closeApp(app) }
})

test('Undoing back past a merge keeps the tab dirty, because the disk holds the other side', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openA(page)
    await editor(page).click()
    await page.keyboard.press('Control+Home')
    await page.keyboard.type('// mine ')
    writeFileSync(join(repo, 'src', 'a.ts'), A_TS.replace('one = 1', 'one = 2'))
    await expect(page.locator('#files-conflict')).toBeVisible({ timeout: 10_000 })
    await page.locator('#files-merge').click()
    const dialog = page.getByRole('region', { name: 'Merge a.ts' })
    await dialog.locator('[data-resolve="0:both"]').click()
    await dialog.locator('#files-merge-complete').click()
    await expect(page.locator('#files-merge-view')).toBeHidden()

    await editor(page).click()
    for (let step = 0; step < 6; step += 1) await page.keyboard.press('Control+z')
    expect(await editorOf(page).flatText()).toContain('export const one = 1')
    expect(await editorOf(page).flatText()).not.toContain('// mine')
    await expect(page.locator('.files-tab.active')).toHaveClass(/dirty/)
    await page.locator('.files-tab.active .files-tab-close').click()
    await expect(page.getByRole('alertdialog')).toContainText('a.ts')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).click()
    expect(diskText(repo, 'src/a.ts')).toContain('one = 2')
  } finally { await closeApp(app) }
})
