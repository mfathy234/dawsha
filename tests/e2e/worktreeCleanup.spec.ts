import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, symlinkSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp, QUIT_BUDGET_MS } from './helpers'

const SCREENS = 'test-results/screens'
const linkType = process.platform === 'win32' ? 'junction' : 'dir'

function git(cwd: string, ...args: string[]): string {
  const identity = ['-c', 'core.autocrlf=false', '-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid']
  return execFileSync('git', [...identity, ...args], { cwd, encoding: 'utf8' }).trim()
}

const branches = (repo: string): string[] => git(repo, 'branch', '--format=%(refname:short)').split('\n').filter(Boolean)

interface Seeded {
  merged: string
  dirty: string
  linked: string
  mine: string
  target: string
}

function seedRepo(folder: string): Seeded {
  git(folder, 'init', '-q', '-b', 'main')
  writeFileSync(join(folder, '.gitignore'), 'node_modules\n')
  writeFileSync(join(folder, 'README.md'), 'hello\n')
  git(folder, 'add', '.')
  git(folder, 'commit', '-q', '-m', 'first')
  const tree = (name: string): string => `${folder}-${name}`
  for (const name of ['merged', 'dirty', 'linked', 'mine']) git(folder, 'worktree', 'add', '-q', '-b', `feature/${name}`, tree(name), 'HEAD')
  writeFileSync(join(tree('dirty'), 'work.txt'), 'x\n')
  git(tree('dirty'), 'add', '.')
  git(tree('dirty'), 'commit', '-q', '-m', 'unmerged work')
  writeFileSync(join(tree('dirty'), 'draft.txt'), 'draft\n')
  const target = join(dirname(folder), 'shared-modules')
  mkdirSync(join(target, 'pkg'), { recursive: true })
  writeFileSync(join(target, 'pkg', 'index.js'), 'keep me\n')
  symlinkSync(target, join(tree('linked'), 'node_modules'), linkType)
  return { merged: tree('merged'), dirty: tree('dirty'), linked: tree('linked'), mine: tree('mine'), target }
}

async function openCleanup(page: import('@playwright/test').Page): Promise<import('@playwright/test').Locator> {
  await page.getByRole('button', { name: 'Project actions for Smoke' }).click()
  await page.getByRole('menuitem', { name: 'Clean up worktrees…' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('heading')).toHaveText('Clean up worktrees in Smoke')
  return dialog
}

test('Clean up worktrees ticks the safe ones, confirms the folders and keeps the target of a junction', async () => {
  const sandbox = createSandbox()
  const seeded = seedRepo(sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox)
  try {
    const dialog = await openCleanup(page)
    const rows = dialog.locator('.wtc-row')
    await expect(rows).toHaveCount(4)
    await expect(dialog.locator('.wtc-status')).toBeHidden()
    await expect(dialog.locator('[data-filter="all"]')).toHaveText('All 4')
    await expect(dialog.locator('[data-filter="safe"]')).toHaveText('Merged & clean 3')
    await expect(dialog.locator('[data-filter="risky"]')).toHaveText('Risky 1')
    await expect(rows.filter({ hasText: 'feature/merged' })).toContainText('Merged')
    const dirty = rows.filter({ hasText: 'feature/dirty' })
    await expect(dirty).toContainText('1 uncommitted file')
    await expect(dirty).toContainText('Never pushed')
    await expect(dirty.locator('input')).not.toBeChecked()
    for (const name of ['merged', 'linked', 'mine']) await expect(rows.filter({ hasText: `feature/${name}` }).locator('input')).toBeChecked()
    await expect(dialog.getByRole('button', { name: 'Remove 3 worktrees' })).toBeVisible()
    await page.screenshot({ path: join(SCREENS, '86-worktree-cleanup.png') })

    await dialog.locator('[data-filter="risky"]').click()
    await expect(rows).toHaveCount(1)
    await dialog.locator('[data-filter="all"]').click()
    await expect(rows).toHaveCount(4)

    await dialog.getByRole('button', { name: 'Remove 3 worktrees' }).click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm.getByRole('heading')).toHaveText('Remove 3 worktrees?')
    await expect(confirm).toContainText('Their branches are merged and they have no uncommitted or unpushed work.')
    await expect(confirm.locator('li')).toHaveCount(3)
    await expect(confirm).toContainText(seeded.linked.replace(/\\/g, '/'))
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    expect(existsSync(seeded.merged)).toBe(true)
    expect(existsSync(seeded.linked)).toBe(true)

    const again = await openCleanup(page)
    await again.getByRole('button', { name: 'Remove 3 worktrees' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Remove 3 worktrees' }).click()
    await expect(page.locator('.toast', { hasText: 'Removed 3 worktrees.' })).toBeVisible()

    expect(existsSync(seeded.merged)).toBe(false)
    expect(existsSync(seeded.linked)).toBe(false)
    expect(existsSync(seeded.mine)).toBe(false)
    expect(existsSync(seeded.dirty)).toBe(true)
    expect(readFileSync(join(seeded.target, 'pkg', 'index.js'), 'utf8')).toBe('keep me\n')
    expect(branches(sandbox.projectFolder)).toEqual(expect.arrayContaining(['feature/merged', 'feature/dirty']))
  } finally {
    expect(await closeApp(app)).toBeLessThan(QUIT_BUDGET_MS)
  }
})

test('a risky worktree needs a second confirm naming what is lost, and Cancel keeps it', async () => {
  const sandbox = createSandbox()
  const seeded = seedRepo(sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox)
  try {
    const dialog = await openCleanup(page)
    const dirty = dialog.locator('.wtc-row', { hasText: 'feature/dirty' })
    await dirty.locator('input').check()
    await expect(dialog.getByRole('button', { name: 'Remove 4 worktrees' })).toBeVisible()
    await dialog.getByRole('button', { name: 'Remove 4 worktrees' }).click()
    await expect(page.getByRole('alertdialog')).toContainText('Some of these may hold work that exists nowhere else.')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Remove 4 worktrees' }).click()
    const risks = page.getByRole('alertdialog')
    await expect(risks).toContainText('feature/dirty (1 uncommitted file, 1 unpushed commit')
    await page.screenshot({ path: join(SCREENS, '87-worktree-risk-confirm.png') })
    await expect(risks.getByRole('button', { name: 'Remove feature/dirty and lose its work' })).toBeVisible()
    await risks.getByRole('button', { name: 'Cancel' }).click()
    for (const path of [seeded.dirty, seeded.merged, seeded.linked, seeded.mine]) expect(existsSync(path)).toBe(true)
    expect(existsSync(join(seeded.dirty, 'draft.txt'))).toBe(true)
  } finally {
    expect(await closeApp(app)).toBeLessThan(QUIT_BUDGET_MS)
  }
})
