import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'
import { writeRunConfigs } from '../e2e/support/debugFixture'

const WATCH_MS = 6000

async function countTimers(page: Page): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __timers?: Record<string, number>; __wrapped?: boolean }
    if (w.__wrapped) return
    w.__wrapped = true
    w.__timers = {}
    for (const name of ['setTimeout', 'setInterval'] as const) {
      const original = window[name].bind(window) as (handler: TimerHandler, timeout?: number, ...args: unknown[]) => number
      ;(window as unknown as Record<string, unknown>)[name] = (handler: TimerHandler, timeout?: number, ...args: unknown[]): number => {
        if (typeof handler !== 'function') return original(handler, timeout, ...args)
        const key = `${name}:${String(handler).replace(/\s+/g, ' ').slice(0, 120)}`
        return original((...inner: unknown[]) => {
          w.__timers![key] = (w.__timers![key] ?? 0) + 1
          return (handler as (...a: unknown[]) => unknown)(...inner)
        }, timeout, ...args)
      }
    }
  })
}

const takeTimers = (page: Page): Promise<Record<string, number>> =>
  page.evaluate(() => {
    const w = window as unknown as { __timers: Record<string, number> }
    const copy = { ...w.__timers }
    for (const key of Object.keys(w.__timers)) delete w.__timers[key]
    return copy
  })

const utilityCount = (app: ElectronApplication): Promise<number> => app.evaluate(({ app: electron }) => electron.getAppMetrics().filter((metric) => metric.type === 'Utility').length)

test('Files with nothing running forks no debug process; hidden Files with an app running ticks nothing from the run bar', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  writeRunConfigs(sandbox.projectFolder, [{ name: 'web server', port: 4451 }])
  const { app, page } = await launchApp(sandbox)
  try {
    await countTimers(page)
    const before = await utilityCount(app)
    await page.locator('#files-button').click()
    await expect(page.locator('#files-runbar')).toBeVisible()
    await page.waitForTimeout(2000)
    expect(await utilityCount(app)).toBe(before)
    await takeTimers(page)
    await page.waitForTimeout(WATCH_MS / 2)
    const idleVisible = await takeTimers(page)
    expect(Object.keys(idleVisible).filter((key) => /formatElapsed|data-t|dataset\.t/.test(key))).toEqual([])

    await page.locator('#run-go').click()
    await expect(page.locator('#run-app')).toBeVisible()
    await page.locator('#files-button').click()
    await expect(page.locator('#files-view')).toBeHidden()
    await page.waitForTimeout(1500)
    await takeTimers(page)
    await page.waitForTimeout(WATCH_MS)
    const hidden = await takeTimers(page)
    const runBarTimers = Object.keys(hidden).filter((key) => /data-t|dataset\.t|arm\(\)|tick\(\)/.test(key))
    expect(runBarTimers).toEqual([])
    expect(await utilityCount(app)).toBe(before)
  } finally {
    await closeApp(app)
  }
})
