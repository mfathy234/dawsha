import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { chromium, expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from '../e2e/helpers'
import { openView } from '../e2e/support/rail'
import { put, writeDebuggable, writeRunConfigs, runGo } from '../e2e/support/debugFixture'
import { editorOf } from '../e2e/support/editorPage'

// Throwaway: real-app Files IDE shots and mockup shots for comparison. Generic sample data only.
const OUT = resolve(__dirname, '../../docs/mockups/shots-ide/real')
const MOCK_HTML = pathToFileURL(resolve(__dirname, '../../docs/mockups/files-ide.html')).href
const SIZES = [{ width: 1440, height: 880 }, { width: 1024, height: 728 }]
const NARROW = [{ width: 1024, height: 728 }]
const FAKE = { DAWSHA_FAKE_DAP: '1' }
const HIT = join(tmpdir(), 'dawsha-fake-hit')
const PROFILER_FIXTURES = resolve(__dirname, '../unit/fixtures/profiler')
const TEST_FIXTURES = resolve(__dirname, '../unit/fixtures/testing')
const CS = 'tests/Shop.Api.Tests/OrdersControllerTests.cs'
const CS_TEXT = 'namespace Shop.Api.Tests;\n\npublic class OrdersControllerTests\n{\n    [Fact]\n    public void Get_returns_order()\n    {\n    }\n\n    [Fact]\n    public void Get_sums_line_totals()\n    {\n        Assert.Equal(124.00m, 81.50m);\n    }\n}\n'

mkdirSync(OUT, { recursive: true })

type Size = { width: number; height: number }

const shot = async (page: Page, name: string): Promise<void> => {
  await page.waitForTimeout(900)
  await page.screenshot({ path: join(OUT, `${name}.png`) })
}

async function openFiles(page: Page, size: Size): Promise<void> {
  await page.setViewportSize(size)
  await page.locator('#files-button').click()
  await openView(page, 'files')
}

async function openFile(page: Page, rel: string): Promise<void> {
  const row = page.locator(`.files-row[data-path="${rel}"]`)
  await expect(async () => {
    if (!(await row.isVisible())) await page.locator('.files-row[data-path="src"]').click()
    await expect(row).toBeVisible({ timeout: 1500 })
  }).toPass({ timeout: 20_000 })
  await row.click()
  await expect(editorOf(page).content).toBeVisible()
}

async function breakOn(page: Page, line: number): Promise<void> {
  await editorOf(page).line(line - 1).click()
  await page.keyboard.press('F9')
  await expect(page.locator(`[data-bp="src/Program.cs:${line}"]`)).toBeVisible()
}

function profilerStub(root: string): string {
  const stub = join(root, 'profiler-stub')
  cpSync(PROFILER_FIXTURES, stub, { recursive: true })
  writeFileSync(join(stub, 'missing.txt'), '')
  return stub
}

function testStub(root: string, folder: string): string {
  const stub = join(root, 'test-stub')
  cpSync(TEST_FIXTURES, stub, { recursive: true })
  for (const name of ['vitest-list.json', 'vitest-results.json']) writeFileSync(join(stub, name), readFileSync(join(stub, name), 'utf8').replaceAll('/repo/', ''))
  mkdirSync(join(folder, 'tests/Shop.Api.Tests'), { recursive: true })
  mkdirSync(join(folder, 'src/Shop.Api'), { recursive: true })
  writeFileSync(join(folder, 'tests/Shop.Api.Tests/Shop.Api.Tests.csproj'), '<Project><ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" Version="17.0.0" /></ItemGroup></Project>')
  writeFileSync(join(folder, CS), CS_TEXT)
  writeFileSync(join(folder, 'src/Shop.Api/OrdersController.cs'), 'public class OrdersController\n{\n    public void A()\n    {\n    }\n}\n'.repeat(3))
  writeFileSync(join(folder, 'package.json'), JSON.stringify({ name: 'shop', devDependencies: { vitest: '3.0.0' } }))
  writeFileSync(join(folder, 'pricing.test.ts'), "test('formats currency with two decimals', () => {})\ndescribe('order lines', () => {\n  it('sums order lines', () => {})\n})\n")
  return stub
}

async function eachSize(sizes: Size[], run: (size: Size) => Promise<void>): Promise<void> {
  for (const size of sizes) await run(size)
}

test.describe('Files IDE real-app shots', () => {
  test.setTimeout(240_000)

  test('shell: explorer with a file open', async () => {
    await eachSize(SIZES, async (size) => {
      const sandbox = createSandbox()
      writeDebuggable(sandbox.projectFolder)
      const { app, page } = await launchApp(sandbox)
      try {
        await openFiles(page, size)
        await openFile(page, 'src/Program.cs')
        await page.keyboard.press('Escape')
        await shot(page, `shell-${size.width}`)
      } finally {
        await closeApp(app)
      }
    })
  })

  test('editing: TypeScript file with the completion list open', async () => {
    await eachSize(SIZES, async (size) => {
      const sandbox = createSandbox()
      writeDebuggable(sandbox.projectFolder)
      put(sandbox.projectFolder, 'orders.ts', 'export const total = 3\n\nconst ids = [1, 2, 3]\n')
      const { app, page } = await launchApp(sandbox)
      try {
        await openFiles(page, size)
        await openFile(page, 'orders.ts')
        await editorOf(page).content.click()
        await page.keyboard.press('Control+End')
        await page.keyboard.press('Enter')
        await page.keyboard.type('console.')
        await expect(async () => {
          if (!(await page.locator('.suggest-widget.visible').isVisible())) await page.keyboard.press('Control+Space')
          await expect(page.locator('.suggest-widget.visible')).toBeVisible({ timeout: 4000 })
        }).toPass({ timeout: 90_000 })
        await page.waitForTimeout(1500)
        await shot(page, `editing-${size.width}`)
      } finally {
        await closeApp(app)
      }
    })
  })

  test('debug: stopped on a breakpoint', async () => {
    await eachSize(SIZES, async (size) => {
      const sandbox = createSandbox()
      writeDebuggable(sandbox.projectFolder)
      rmSync(HIT, { force: true })
      const { app, page } = await launchApp(sandbox, FAKE)
      try {
        await openFiles(page, size)
        await openFile(page, 'src/Program.cs')
        await openView(page, 'debug')
        await breakOn(page, 5)
        await page.locator('#dbg-start').click()
        await expect(page.locator('#dbg-pause')).toBeVisible({ timeout: 30_000 })
        writeFileSync(HIT, '')
        await expect(page.locator('#dbg-continue')).toBeVisible({ timeout: 15_000 })
        await expect(page.locator('.dbg-frame.current')).toContainText('Program.cs:5')
        await shot(page, `debug-${size.width}`)
      } finally {
        await closeApp(app)
      }
    })
  })

  test('run-running: a configuration running from the run bar', async () => {
    await eachSize(SIZES, async (size) => {
      const sandbox = createSandbox()
      writeRunConfigs(sandbox.projectFolder, [{ name: 'web server', port: 4391 }])
      const { app, page } = await launchApp(sandbox)
      try {
        await openFiles(page, size)
        await expect(page.locator('#run-config')).toContainText('web server')
        await runGo(page)
        await expect(page.locator('#run-app')).toContainText('web server')
        await expect(page.locator('#run-app .run-url')).toHaveText('http://localhost:4391')
        await shot(page, `run-running-${size.width}`)
      } finally {
        await closeApp(app)
      }
    })
  })

  test('profiler at 1024: counters, flame graph, hot spots, heap diff', async () => {
    const sandbox = createSandbox()
    const stub = profilerStub(sandbox.root)
    mkdirSync(join(sandbox.projectFolder, 'src'), { recursive: true })
    writeFileSync(join(sandbox.projectFolder, 'src', 'OrderService.cs'), 'namespace Shop.Orders;\n\npublic class OrderService\n{\n    public int Pad() => 1;\n\n    public Order Load(Guid id)\n    {\n        return null;\n    }\n}\n')
    const { app, page } = await launchApp(sandbox, { DAWSHA_PROFILER_STUB: stub })
    try {
      await page.setViewportSize(NARROW[0])
      await page.locator('#files-button').click()
      await openView(page, 'profiler')
      await expect(page.locator('#files-prof-target')).toBeVisible()
      await page.locator('#files-prof-counters-open').click()
      await expect(page.locator('#files-prof-kpi-cpu')).not.toHaveText('–', { timeout: 15_000 })
      await expect(page.locator('.prof-plot', { hasText: 'GC collections per second' })).toHaveCount(1)
      await shot(page, 'profiler-counters-1024')
      await page.locator('#files-prof-close').click()
      await expect(page.locator('#files-prof-overlay')).toHaveCount(0)

      await page.locator('#files-prof-record').click()
      await expect(page.locator('#files-prof-recording')).toBeVisible()
      await page.waitForTimeout(1500)
      await page.locator('#files-prof-stop').click()
      await expect(page.locator('#files-prof-canvas')).toBeVisible()
      await expect(page.locator('[data-trace]')).toContainText('11 samples')
      await shot(page, 'profiler-flame-1024')

      await page.locator('#files-prof-tab-hot').click()
      await expect(page.locator('[data-hot="Shop.Orders.OrderService.Load(Guid)"]')).toContainText('40.0 ms')
      await shot(page, 'profiler-hot-1024')

      if (await page.locator('#files-prof-close').isVisible()) await page.locator('#files-prof-close').click()
      await page.locator('#files-prof-heap-snap').click()
      await expect(page.locator('#files-prof-heap-note')).toContainText('second snapshot')
      await page.locator('#files-prof-heap-take').click()
      await expect(page.locator('#files-prof-heap-delta')).toContainText('+18.4 MB')
      await shot(page, 'profiler-heap-1024')
    } finally {
      await closeApp(app)
    }
  })

  test('tests at 1024: tree with run results and the results panel', async () => {
    const sandbox = createSandbox()
    const stub = testStub(sandbox.root, sandbox.projectFolder)
    const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
    try {
      await page.setViewportSize(NARROW[0])
      await page.locator('#files-button').click()
      await openView(page, 'tests')
      await expect(page.locator('#files-tests')).toBeVisible()
      await page.locator('#tests-refresh').click()
      await expect(page.locator('.tests-row[data-kind="test"]')).toHaveCount(7)
      await page.locator('#tests-run-all').click()
      await expect(page.locator('#tests-summary')).toContainText('2 skipped')
      const failing = page.locator('.tests-row[data-test-id$="OrdersControllerTests.Get_sums_line_totals"]')
      await shot(page, 'tests-1024-before-click')
      const rects = await page.locator('.tests-row[data-kind="test"]').evaluateAll((els) => els.map((el) => { const r = el.getBoundingClientRect(); return `${el.getAttribute('data-test-id')} top=${Math.round(r.top)} h=${Math.round(r.height)} left=${Math.round(r.left)} w=${Math.round(r.width)}` }))
      writeFileSync(join(OUT, 'tests-1024-rects.txt'), rects.join('\n'))
      await failing.dispatchEvent('click')
      await expect(page.locator('#tests-detail')).toContainText('Expected')
      await shot(page, 'tests-1024')
      await page.locator('#files-run-toggle').click()
      await page.locator('#files-ptab-test-results').click()
      await expect(page.locator('#files-test-results')).toContainText('Failed Get_sums_line_totals')
      await shot(page, 'tests-results-panel-1024')
    } finally {
      await closeApp(app)
    }
  })
})

test('mockup captures from files-ide.html', async () => {
  test.setTimeout(180_000)
  const states: Array<[string, string]> = [
    ['shell', '#shell'],
    ['editing', '#editing'],
    ['debug', '#debug'],
    ['run-running', '#run/running'],
    ['profiler-counters', '#profiler/counters'],
    ['profiler-heap', '#profiler/heap'],
    ['profiler-flame', '#profiler/flame-b'],
    ['profiler-hot', '#profiler/hot'],
    ['tests', '#tests']
  ]
  const browser = await chromium.launch()
  try {
    for (const size of SIZES) {
      for (const [name, hash] of states) {
        const page = await browser.newPage({ viewport: size })
        await page.goto(`${MOCK_HTML}${hash}`)
        await page.waitForTimeout(1200)
        await page.screenshot({ path: join(OUT, `mock-${name}-${size.width}.png`) })
        await page.close()
      }
    }
  } finally {
    await browser.close()
  }
})

export type { Sandbox }
