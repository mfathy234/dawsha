import { existsSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

const IDLE_MS = Number(process.env.PERF_IDLE_MS ?? 20_000)

test('the notification center, clipboard history, shortcuts and themes cost nothing while the window is hidden', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.evaluate(() => window.gridApi.writeClipboard('npm run build'))
    const logPath = join(await app.evaluate(({ app: electron }) => electron.getPath('logs')), 'dawsha-slow.log')
    const before = existsSync(logPath) ? readFileSync(logPath, 'utf8').split('\n').length : 0
    const processes = (): Promise<number> => app.evaluate(({ app: electron }) => electron.getAppMetrics().length)
    const startCount = await processes()
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].hide())
    const stats = await app.evaluate(async () => {
      const cpu = process.cpuUsage()
      await new Promise((resolve) => setTimeout(resolve, 5000))
      const used = process.cpuUsage(cpu)
      return { cpuMs: (used.user + used.system) / 1000 }
    })
    await page.waitForTimeout(IDLE_MS)
    const after = existsSync(logPath) ? readFileSync(logPath, 'utf8').split('\n').filter((line, index) => index >= before && line.includes('main blocked')) : []
    expect(await processes()).toBeLessThanOrEqual(startCount)
    expect(after).toEqual([])
    expect(stats.cpuMs).toBeLessThan(500)
    const clips = join(sandbox.userData, 'clipboard-history.bin')
    const written = existsSync(clips) ? statSync(clips).mtimeMs : 0
    await page.waitForTimeout(3000)
    expect(existsSync(clips) ? statSync(clips).mtimeMs : 0).toBe(written)
  } finally {
    await closeApp(app)
  }
})
