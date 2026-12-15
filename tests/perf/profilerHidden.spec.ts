import { openView } from '../e2e/support/rail'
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
    await openView(page, 'profiler')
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

test('an open Profiler stops its counters, polling and clock while Files is hidden, and resumes when Files returns', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  const stub = join(sandbox.root, 'profiler-stub')
  cpSync(join(__dirname, '../unit/fixtures/profiler'), stub, { recursive: true })
  writeFileSync(join(stub, 'missing.txt'), '')
  const { app, page } = await launchApp(sandbox, { DAWSHA_PROFILER_STUB: stub })
  try {
    await page.locator('#files-button').click()
    await openView(page, 'profiler')
    await page.locator('#files-prof-counters-open').click()
    await expect(page.locator('#files-prof-kpi-cpu')).not.toHaveText('–', { timeout: 15_000 })
    await app.evaluate(({ ipcMain }) => {
      const g = globalThis as unknown as { __profilerIpc?: Record<string, number> }
      const counts: Record<string, number> = {}
      g.__profilerIpc = counts
      const handlers = (ipcMain as unknown as { _invokeHandlers?: Map<string, (...args: unknown[]) => unknown> })._invokeHandlers
      for (const [channel, handler] of [...(handlers?.entries() ?? [])]) {
        if (!channel.startsWith('profiler:')) continue
        handlers?.set(channel, (...args: unknown[]) => { counts[channel] = (counts[channel] ?? 0) + 1; return handler(...args) })
      }
    })
    const taken = (): Promise<Record<string, number>> => app.evaluate(() => {
      const g = globalThis as unknown as { __profilerIpc: Record<string, number> }
      const copy = { ...g.__profilerIpc }
      for (const key of Object.keys(g.__profilerIpc)) delete g.__profilerIpc[key]
      return copy
    })
    await page.waitForTimeout(2500)
    expect((await taken())['profiler:counters-read'] ?? 0).toBeGreaterThan(0)

    await page.locator('#files-button').click()
    await expect(page.locator('#files-view')).toBeHidden()
    await page.waitForTimeout(1500)
    await taken()
    await page.waitForTimeout(6000)
    const hidden = await taken()
    expect(Object.keys(hidden).filter((channel) => channel !== 'profiler:counters-stop')).toEqual([])

    await page.locator('#files-button').click()
    await expect(page.locator('#files-view')).toBeVisible()
    await expect.poll(async () => (await taken())['profiler:counters-read'] ?? 0, { timeout: 15_000 }).toBeGreaterThan(0)
  } finally { await closeApp(app) }
})
