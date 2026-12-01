import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp, QUIT_BUDGET_MS } from './helpers'

const alive = (pid: number): boolean => {
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    return (error as NodeJS.ErrnoException).code === 'EPERM'
  }
}

test('quitting leaves no Chromium child process behind, the network service included', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  let children: number[] = []
  try {
    await expect(page.locator('.sidebar')).toBeVisible()
    children = await app.evaluate(({ app: electronApp }) => electronApp.getAppMetrics().map((metric) => metric.pid).filter((pid) => pid !== process.pid))
    expect(children.length).toBeGreaterThan(0)
  } finally {
    expect(await closeApp(app)).toBeLessThan(QUIT_BUDGET_MS)
  }
  await expect.poll(() => children.filter(alive), { timeout: 10_000 }).toEqual([])
})
