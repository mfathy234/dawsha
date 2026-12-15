import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

const git = (cwd: string, ...args: string[]): void => {
  execFileSync('git', ['-c', 'core.autocrlf=false', '-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid', ...args], { cwd, encoding: 'utf8' })
}

function makeRepo(sandbox: Sandbox): string {
  const repo = sandbox.projectFolder
  mkdirSync(join(repo, 'src'), { recursive: true })
  mkdirSync(join(repo, 'docs'), { recursive: true })
  git(repo, 'init', '-q', '-b', 'main')
  writeFileSync(join(repo, '.gitignore'), '.env\n')
  writeFileSync(join(repo, '.env'), 'TOKEN=1\n')
  writeFileSync(join(repo, 'src', 'a.ts'), 'export const a = 1\n')
  writeFileSync(join(repo, 'src', 'b.ts'), 'export const b = 2\n')
  writeFileSync(join(repo, 'src', 'c.ts'), 'export const c = 3\n')
  writeFileSync(join(repo, 'docs', 'guide.md'), '# guide\n')
  writeFileSync(join(repo, 'README.md'), '# hello\n')
  git(repo, 'add', '.')
  git(repo, 'commit', '-q', '-m', 'first')
  return repo
}

const row = (page: Page, path: string) => page.locator(`.files-row[data-path="${path}"]`)

async function openFiles(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1024, height: 728 })
  await page.locator('#files-button').click()
  await expect(page.locator('#files-view')).toBeVisible()
  await expect(row(page, 'src')).toBeVisible()
}

async function typeName(page: Page, name: string): Promise<void> {
  const input = page.locator('.files-edit-input')
  await expect(input).toBeFocused()
  await input.fill(name)
  await input.press('Enter')
}

test('the tree comes first and a new file and a new folder are made in place', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    const treeBox = await page.locator('.files-sec[data-section="tree"]').boundingBox()
    const changesBox = await page.locator('.files-sec[data-section="changes"]').boundingBox()
    expect(treeBox!.y).toBeLessThan(changesBox!.y)

    await row(page, 'src').click()
    await page.locator('#files-new-file').click()
    await page.locator('.files-edit-input').fill('a.ts')
    await expect(page.locator('.files-edit-error')).toContainText('already exists')
    await page.locator('.files-edit-input').press('Enter')
    await expect(page.locator('.files-edit-input')).toBeVisible()
    await typeName(page, 'fresh.ts')
    await expect(row(page, 'src/fresh.ts')).toBeVisible()
    expect(existsSync(join(repo, 'src', 'fresh.ts'))).toBe(true)
    await expect(page.locator('.files-tab.active')).toContainText('fresh.ts')

    await row(page, 'docs').click()
    await page.locator('#files-new-folder').click()
    await page.locator('.files-edit-input').fill('..')
    await expect(page.locator('.files-edit-error')).toBeVisible()
    await typeName(page, 'notes')
    await expect(row(page, 'docs/notes')).toBeVisible()
    expect(existsSync(join(repo, 'docs', 'notes'))).toBe(true)
  } finally {
    await closeApp(app)
  }
})

test('F2 renames in place, and drag moves a file onto a folder without overwriting', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'src').click()
    await row(page, 'src/b.ts').click()
    await page.locator('#files-tree').focus()
    await page.keyboard.press('F2')
    await typeName(page, 'bee.ts')
    await expect(row(page, 'src/bee.ts')).toBeVisible()
    await expect(row(page, 'src/b.ts')).toHaveCount(0)
    expect(existsSync(join(repo, 'src', 'bee.ts'))).toBe(true)

    await row(page, 'src/c.ts').dragTo(row(page, 'docs'))
    await expect.poll(() => existsSync(join(repo, 'docs', 'c.ts'))).toBe(true)
    expect(existsSync(join(repo, 'src', 'c.ts'))).toBe(false)
    await expect(row(page, 'docs/c.ts')).toBeVisible()
  } finally {
    await closeApp(app)
  }
})

test('Ctrl and Shift select several rows, and Delete asks first, naming what goes', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'src').click()
    await row(page, 'src/a.ts').click()
    await row(page, 'src/c.ts').click({ modifiers: ['Shift'] })
    await expect(page.locator('.files-row.selected')).toHaveCount(3)
    await page.keyboard.press('Delete')
    const dialog = page.getByRole('alertdialog')
    await expect(dialog.getByRole('heading')).toHaveText('Delete 3 items?')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    expect(existsSync(join(repo, 'src', 'a.ts'))).toBe(true)

    await row(page, 'src/b.ts').click()
    await page.locator('#files-tree').focus()
    await page.keyboard.press('Delete')
    await expect(page.getByRole('alertdialog').getByRole('heading')).toHaveText('Delete b.ts?')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete b.ts' }).click()
    await expect(row(page, 'src/b.ts')).toHaveCount(0)
    await expect.poll(() => existsSync(join(repo, 'src', 'b.ts'))).toBe(false)
  } finally {
    await closeApp(app)
  }
})

test('the filter keeps matches and their folders, and Escape clears it', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await page.locator('#files-filter').fill('guide')
    await expect(row(page, 'docs/guide.md')).toBeVisible()
    await expect(row(page, 'docs')).toBeVisible()
    await expect(row(page, 'README.md')).toHaveCount(0)
    await expect(row(page, 'docs/guide.md').locator('.files-match')).toHaveText('guide')
    await page.locator('#files-filter').press('Escape')
    await expect(row(page, 'README.md')).toBeVisible()
  } finally {
    await closeApp(app)
  }
})

test('Show ignored lists .env dimmed, it opens, and the choice is kept', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await expect(row(page, '.env')).toHaveCount(0)
    await page.locator('#files-show-ignored').click()
    await expect(row(page, '.env')).toBeVisible()
    await expect(row(page, '.env')).toHaveClass(/ignored/)
    await expect(page.locator('#files-show-ignored')).toHaveAttribute('aria-pressed', 'true')
    await row(page, '.env').click()
    await expect(page.locator('.files-tab.active')).toContainText('.env')
    await page.locator('#files-show-ignored').click()
    await expect(row(page, '.env')).toHaveCount(0)
  } finally {
    await closeApp(app)
  }
})

test('a file made outside the app shows up without a reload of the whole tree', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const repo = makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'src').click()
    await row(page, 'src/a.ts').click()
    writeFileSync(join(repo, 'src', 'outside.ts'), 'x\n')
    await expect(row(page, 'src/outside.ts')).toBeVisible({ timeout: 10_000 })
    await expect(row(page, 'src/outside.ts').locator('.files-badge')).toHaveText('A', { timeout: 10_000 })
  } finally {
    await closeApp(app)
  }
})
