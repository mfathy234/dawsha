import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const FIXTURES = join(__dirname, '../unit/fixtures/profiler')

async function openProfilerTab(page: Page): Promise<void> {
  if (!(await page.locator('#files-mode-profiler').isVisible())) {
    await expect(page.locator('#files-modes-more')).toBeVisible()
    await page.locator('#files-modes-more').click()
    await page.getByRole('menuitem', { name: 'Profiler' }).click()
  } else await page.locator('#files-mode-profiler').click()
  await expect(page.locator('#files-profiler')).toBeVisible()
}

function stubFolder(root: string, missing = ''): string {
  const stub = join(root, 'profiler-stub')
  cpSync(FIXTURES, stub, { recursive: true })
  writeFileSync(join(stub, 'missing.txt'), missing)
  return stub
}

const spawned = (stub: string): number => (existsSync(join(stub, 'spawned.log')) ? readFileSync(join(stub, 'spawned.log'), 'utf8').split('\n').filter((line) => line === 'counters').length : 0)

test('Profiler: install prompt, live counters, record to a flame graph, hot spots, heap diff, and nothing runs while hidden', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  const stub = stubFolder(sandbox.root, 'dotnet-gcdump')
  mkdirSync(join(sandbox.projectFolder, 'src'), { recursive: true })
  writeFileSync(join(sandbox.projectFolder, 'src', 'OrderService.cs'), 'namespace Shop.Orders;\n\npublic class OrderService\n{\n    public int Pad() => 1;\n\n    public Order Load(Guid id)\n    {\n        return null;\n    }\n}\n')
  const { app, page } = await launchApp(sandbox, { DAWSHA_PROFILER_STUB: stub, DAWSHA_PROFILER_EXPORT_TO: join(sandbox.root, 'exported-trace.json') })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    expect(spawned(stub)).toBe(0)
    await openProfilerTab(page)

    await expect(page.locator('#files-prof-target')).toHaveValue('18420')
    expect(spawned(stub)).toBe(0)
    await expect(page.locator('#files-prof-overlay')).toHaveCount(0)
    await expect(page.locator('#files-prof-heap-snap')).toBeDisabled()
    await page.locator('#files-prof-counters-open').click()
    await expect(page.locator('#files-prof-title')).toHaveText('Profiler')
    await expect(page.locator('#files-prof-kpi-cpu')).not.toHaveText('–', { timeout: 15_000 })
    await expect(page.locator('#files-prof-kpi-memory')).toContainText('MB')
    await expect(page.locator('.prof-plot', { hasText: 'GC collections per second' })).toHaveCount(1)
    await expect(page.locator('#files-prof-kpi-gc2')).toContainText('/ min')
    await page.locator('#files-prof-close').click()
    await expect(page.locator('#files-prof-overlay')).toHaveCount(0)

    await page.locator('[data-install="dotnet-gcdump"]').click()
    const dialog = page.getByRole('alertdialog')
    await expect(dialog).toContainText('dotnet tool install -g dotnet-gcdump')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    expect(existsSync(join(stub, 'installs.log'))).toBe(false)
    await page.locator('[data-install="dotnet-gcdump"]').click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Install dotnet-gcdump' }).click()
    await expect(page.locator('[data-install]')).toHaveCount(0)
    expect(readFileSync(join(stub, 'installs.log'), 'utf8')).toContain('dotnet tool install -g dotnet-gcdump')

    const parsers = (): Promise<number> => app.evaluate(({ app: electron }) => electron.getAppMetrics().filter((metric) => metric.name === 'Dawsha Trace Parser').length)
    expect(await parsers()).toBe(0)
    await expect(page.locator('#files-prof-side')).toContainText('None yet')
    await page.locator('#files-prof-record').click()
    await expect(page.locator('#files-prof-recording')).toContainText('Shop.Api')
    await expect(page.locator('#files-prof-title')).toHaveText('Recording')
    await page.locator('#files-prof-stop').click()
    await expect(page.locator('#files-prof-canvas')).toBeVisible()
    await expect(page.locator('#files-prof-title')).toContainText('Trace')
    await expect(page.locator('#files-prof-info')).toContainText('Select a frame')
    await expect(page.locator('[data-trace]')).toHaveCount(1)
    await expect(page.locator('[data-trace]')).toContainText('11 samples')
    await expect.poll(parsers).toBe(0)
    await page.locator('#files-prof-canvas').focus()
    await page.keyboard.press('ArrowDown')
    await expect(page.locator('#files-prof-frame')).toContainText('OrdersController')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowRight')
    await expect(page.locator('#files-prof-info')).toContainText('% of samples')
    await page.keyboard.press('Enter')
    await expect(page.locator('#files-prof-reset')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('#files-prof-reset')).toBeHidden()
    await page.locator('#files-prof-search').fill('npgsql')

    const exported = join(sandbox.root, 'exported-trace.json')
    await page.locator('#files-prof-export').click()
    await expect.poll(() => existsSync(exported)).toBe(true)
    expect(JSON.parse(readFileSync(exported, 'utf8')).profiles).toHaveLength(2)
    await page.locator('#files-prof-tab-hot').click()
    await expect(page.locator('[data-hot="Shop.Orders.OrderService.Load(Guid)"]')).toContainText('40.0 ms')
    await page.locator('[data-sort="name"]').click()
    await expect(page.locator('.prof-hot-row[data-hot]').first()).toHaveAttribute('data-hot', 'libcoreclr!JIT_New')
    for (const size of [{ width: 1440, height: 900 }, { width: 1024, height: 728 }]) {
      await page.setViewportSize(size)
      await expect(page.locator('[data-hot="Shop.Orders.OrderService.Load(Guid)"] button')).toBeInViewport()
      const overflow = await page.locator('#files-prof-overlay').evaluate((el) => el.scrollWidth - el.clientWidth)
      expect(overflow).toBeLessThanOrEqual(1)
    }
    await page.locator('[data-hot="Shop.Orders.OrderService.Load(Guid)"] button').click()
    await expect(page.locator('.files-tab.active')).toContainText('OrderService.cs')

    await page.locator('#files-prof-close').click()
    await page.locator('#files-prof-heap-snap').click()
    await expect(page.locator('#files-prof-heap-note')).toContainText('second snapshot')
    await page.locator('#files-prof-heap-take').click()
    await expect(page.locator('#files-prof-heap-delta')).toContainText('+18.4 MB')
    await expect(page.locator('[data-type="Shop.Orders.OrderLine"]')).toContainText('+12,480')

    await page.locator('#files-prof-tab-counters').click()
    await expect(page.locator('#files-prof-kpi-cpu')).not.toHaveText('–')
    await page.locator('#files-prof-close').click()
    await page.waitForTimeout(1500)
    const before = spawned(stub)
    await page.waitForTimeout(3000)
    expect(spawned(stub)).toBe(before)
    await page.locator('#files-prof-counters-open').click()
    await expect(page.locator('#files-prof-kpi-cpu')).not.toHaveText('–', { timeout: 10_000 })
    expect(spawned(stub)).toBeGreaterThan(before)
  } finally {
    await closeApp(app)
  }
})

test('Profiler: without the SDK tools it explains what is missing and starts nothing', async () => {
  test.setTimeout(90_000)
  const sandbox = createSandbox()
  const stub = stubFolder(sandbox.root, 'dotnet-trace\ndotnet-counters\ndotnet-gcdump')
  const { app, page } = await launchApp(sandbox, { DAWSHA_PROFILER_STUB: stub })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await openProfilerTab(page)
    await expect(page.locator('[data-install]')).toHaveCount(3)
    await expect(page.locator('#files-prof-record')).toBeDisabled()
    await page.locator('#files-prof-counters-open').click()
    await expect(page.locator('#files-prof-counter-status')).toContainText('dotnet-counters is not installed')
    await page.waitForTimeout(1500)
    expect(spawned(stub)).toBe(0)
  } finally {
    await closeApp(app)
  }
})
