import { mkdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const OUTDATED = readFileSync(join(__dirname, '../unit/fixtures/deps/npm-outdated.json'), 'utf8')

function fixtureProject(root: string, stub: string): void {
  mkdirSync(stub, { recursive: true })
  writeFileSync(join(root, 'package.json'), JSON.stringify({ name: 'storefront', version: '1.0.0', dependencies: { rxjs: '7.8.1' } }))
  writeFileSync(join(stub, 'check-npm.txt'), OUTDATED)
}

test('Dependencies checks only when asked, lists current, wanted and latest, and updates after a confirm that names the packages', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const stub = join(sandbox.root, 'deps-stub')
  fixtureProject(sandbox.projectFolder, stub)
  const { app, page } = await launchApp(sandbox, { DAWSHA_DEPS_STUB: stub })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await page.locator('#files-run-toggle').click()
    await page.locator('#files-ptab-deps').click()
    await expect(page.locator('#files-deps-summary')).toContainText('npm · not checked yet')
    await expect(page.locator('#files-deps-idle')).toContainText('Nothing runs until you press Check')
    await expect(page.locator('.files-deps-row[data-dep]')).toHaveCount(0)

    await page.locator('#files-deps-check').click()
    await expect(page.locator('#files-deps-summary')).toContainText('4 available updates, 1 major')
    await expect(page.locator('#files-deps-summary')).toContainText('checked just now')
    const core = page.locator('.files-deps-row[data-dep="@angular/core"]')
    await expect(core).toContainText('19.2.4')
    await expect(core).toContainText('19.2.9')
    await expect(core).toContainText('20.0.1')
    await expect(core).toContainText('Major, may break')
    await expect(page.locator('.files-deps-row[data-dep="left-pad"]')).toContainText('not installed')

    await page.locator('#files-deps-filter').selectOption('major')
    await expect(page.locator('.files-deps-row[data-dep]')).toHaveCount(1)
    await page.locator('#files-deps-filter').selectOption('all')
    await expect(page.locator('.files-deps-row[data-dep]')).toHaveCount(4)


    await page.locator('[data-update="@angular/core"]').click()
    await expect(page.getByRole('alertdialog')).toContainText('Major updates can break your code')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).click()
    await expect(page.getByRole('alertdialog')).toBeHidden()
    await expect(page.locator('#files-deps-update')).toBeDisabled()
    await page.locator('[data-pick="rxjs"]').check()
    await page.locator('[data-pick="typescript"]').check()
    await expect(page.locator('#files-deps-command')).toHaveText('npm install rxjs@7.8.2 typescript@5.8.3')

    await page.locator('#files-deps-update').click()
    const dialog = page.getByRole('alertdialog')
    await expect(dialog).toContainText('rxjs, typescript')
    await expect(dialog).toContainText('npm install rxjs@7.8.2 typescript@5.8.3')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(dialog).toBeHidden()
    expect(existsSync(join(stub, 'updates.log'))).toBe(false)

    await page.locator('#files-deps-update').click()
    await expect(dialog.getByRole('button', { name: 'Update rxjs and typescript' })).toBeVisible()
    await dialog.getByRole('button', { name: 'Update rxjs and typescript' }).click()
    await expect(page.locator('#files-deps-state')).toHaveText('Updated')
    await expect(page.locator('#files-deps-output')).toContainText('npm install rxjs@7.8.2 typescript@5.8.3')
    expect(readFileSync(join(stub, 'updates.log'), 'utf8').trim()).toBe('npm install rxjs@7.8.2 typescript@5.8.3')
  } finally {
    await closeApp(app)
  }
})

test('a failing update shows its output and the failure', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const stub = join(sandbox.root, 'deps-stub')
  fixtureProject(sandbox.projectFolder, stub)
  writeFileSync(join(stub, 'update-fail.txt'), '1')
  const { app, page } = await launchApp(sandbox, { DAWSHA_DEPS_STUB: stub })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await page.locator('#files-run-toggle').click()
    await page.locator('#files-ptab-deps').click()
    await page.locator('#files-deps-check').click()
    await page.locator('[data-update="rxjs"]').click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Update rxjs' }).click()
    await expect(page.locator('#files-deps-state')).toHaveText('Update failed')
    await expect(page.locator('#files-deps-output')).toContainText('the install failed')
  } finally {
    await closeApp(app)
  }
})
