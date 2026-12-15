import { cpSync, existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

test('the Profiler starts no tool and adds no "main blocked" lines until its view is open, and stops them when it is closed', async () => {
  const sandbox = createSandbox()
  const stub = join(sandbox.root, 'profiler-stub')
  cpSync(join(__dirname, '../unit/fixtures/profiler'), stub, { recursive: true })
  writeFileSync(join(stub, 'missing.txt'), '')
  const { app, page } = await launchApp(sandbox, { DAWSHA_PROFILER_STUB: stub })
  try {
    await page.locator('#files-button').click()
    await page.waitForTimeout(4000)
    expect(existsSync(join(stub, 'spawned.log'))).toBe(false)
    if (await page.locator('#files-mode-profiler').isVisible()) await page.locator('#files-mode-profiler').click()
    else {
      await page.locator('#files-modes-more').click()
      await page.getByRole('menuitem', { name: 'Profiler' }).click()
    }
    await page.locator('#files-prof-counters-open').click()
    await expect(page.locator('#files-prof-kpi-cpu')).not.toHaveText('–', { timeout: 15_000 })
    await page.locator('#files-prof-close').click()
    await page.waitForTimeout(1500)
    const count = (): number => readFileSync(join(stub, 'spawned.log'), 'utf8').split('\n').filter(Boolean).length
    const before = count()
    await page.waitForTimeout(6000)
    expect(count()).toBe(before)
    const slow = join(await app.evaluate(({ app: electron }) => electron.getPath('logs')), 'dawsha-slow.log')
    const lines = existsSync(slow) ? readFileSync(slow, 'utf8').split('\n').filter((line) => line.includes('main blocked')) : []
    expect(lines).toEqual([])
  } finally { await closeApp(app) }
})
