import { cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { join, resolve } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from '../e2e/helpers'
import { editorOf } from '../e2e/support/editorPage'

const OUT = resolve(__dirname, '../../docs/mockups/shots-ide-tools')
const TEST_FIXTURES = join(__dirname, '../unit/fixtures/testing')
const PROFILER_FIXTURES = join(__dirname, '../unit/fixtures/profiler')
const CS = 'tests/Shop.Api.Tests/OrdersControllerTests.cs'
const CS_TEXT = 'namespace Shop.Api.Tests;\n\npublic class OrdersControllerTests\n{\n    [Fact]\n    public void Get_returns_order()\n    {\n    }\n\n    [Fact]\n    public void Get_sums_line_totals()\n    {\n        Assert.Equal(124.00m, 81.50m);\n    }\n}\n'
const A_TS = 'export const one = 1\nexport function run() {\n  return one\n}\n'
const SIZES = [
  { name: '1440x900', width: 1440, height: 900 },
  { name: '1024x728', width: 1024, height: 728 }
] as const

const git = (cwd: string, ...args: string[]): string =>
  execFileSync('git', ['-c', 'core.autocrlf=false', '-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid', ...args], { cwd, encoding: 'utf8' }).trim()

const diskText = (repo: string, rel: string): string => readFileSync(join(repo, ...rel.split('/')), 'utf8')
const editor = (page: Page) => editorOf(page).content

function shot(page: Page, name: string, size: string): Promise<Buffer> {
  mkdirSync(OUT, { recursive: true })
  return page.screenshot({ path: join(OUT, `${name}-${size}.png`), animations: 'disabled' })
}

async function settle(page: Page): Promise<void> {
  await page.evaluate(() => document.fonts.ready)
  await page.waitForTimeout(400)
}

// Logs geometry for the named elements so clipping can be read from the run output.
// clipX/clipY = scrollWidth/scrollHeight minus client size (above 0 means content is cut off or scrollable).
async function layoutReport(page: Page, label: string, selectors: string[]): Promise<void> {
  const rows = await page.evaluate((sels: string[]) => {
    const vw = window.innerWidth
    const vh = window.innerHeight
    return sels.map((sel) => ({
      sel,
      items: Array.from(document.querySelectorAll<HTMLElement>(sel)).slice(0, 12).map((el) => {
        const r = el.getBoundingClientRect()
        return {
          w: Math.round(r.width),
          h: Math.round(r.height),
          inView: r.width > 0 && r.top >= 0 && r.left >= 0 && r.bottom <= vh && r.right <= vw,
          clipX: el.scrollWidth - el.clientWidth,
          clipY: el.scrollHeight - el.clientHeight
        }
      })
    }))
  }, selectors)
  console.log(`LAYOUT ${label} viewport=${page.viewportSize()!.width}x${page.viewportSize()!.height} ${JSON.stringify(rows)}`)
}

// ---------- Tests ----------

function testFixtureProject(root: string, folder: string): string {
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

async function openTestsTab(page: Page): Promise<void> {
  if (!(await page.locator('#files-mode-tests').isVisible())) {
    await page.locator('#files-modes-more').click()
    await page.getByRole('menuitem', { name: 'Tests' }).click()
  } else await page.locator('#files-mode-tests').click()
  await expect(page.locator('#files-tests')).toBeVisible()
}

for (const size of SIZES) {
  test(`Tests side view and Test results tab at ${size.name}`, async () => {
    test.setTimeout(180_000)
    const sandbox: Sandbox = createSandbox()
    const stub = testFixtureProject(sandbox.root, sandbox.projectFolder)
    const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
    try {
      await page.setViewportSize({ width: size.width, height: size.height })
      await page.locator('#files-button').click()
      await openTestsTab(page)
      await page.locator('#tests-refresh').click()
      await expect(page.locator('.tests-row[data-kind="test"]')).toHaveCount(7)
      await page.locator('#tests-run-all').click()
      await expect(page.locator('#tests-summary')).toContainText('2 skipped')
      await expect(page.locator('#tests-fail')).toHaveText('3')
      await settle(page)
      await layoutReport(page, 'tests', ['#files-tests', '#tests-tree', '.tests-row[data-kind="test"] .tests-name', '#files-panel-body'])
      await shot(page, 'app-tests', size.name)

      await page.locator('#files-run-toggle').click()
      await page.locator('#files-ptab-test-results').click()
      await expect(page.locator('#files-test-results')).toContainText('Failed Get_sums_line_totals')
      await settle(page)
      await layoutReport(page, 'test-results', ['#files-panel-body', '#files-test-results'])
      await shot(page, 'app-tests-results', size.name)
    } finally {
      await closeApp(app)
    }
  })
}

// ---------- Explorer tab row (1024 only) ----------

function makeRepo(sandbox: Sandbox): string {
  const repo = sandbox.projectFolder
  mkdirSync(join(repo, 'src'), { recursive: true })
  git(repo, 'init', '-q', '-b', 'main')
  writeFileSync(join(repo, 'src', 'a.ts'), A_TS)
  git(repo, 'add', '.')
  git(repo, 'commit', '-q', '-m', 'first')
  return repo
}

async function openHistoryTab(page: Page): Promise<void> {
  const tab = page.locator('#files-mode-history')
  if (!(await tab.isVisible())) {
    await page.locator('#files-modes-more').click()
    await page.getByRole('menuitem', { name: 'History' }).click()
  } else {
    await tab.click()
  }
  await expect(page.locator('#files-history')).toBeVisible()
}

async function openFileA(page: Page): Promise<void> {
  await page.locator('#files-button').click()
  await page.locator('.files-row[data-path="src"]').click()
  await page.locator('.files-row[data-path="src/a.ts"]').click()
  await expect(editor(page)).toContainText('export function run')
}

test('Explorer tab row at 1024 with Tests and History selected', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  const stub = testFixtureProject(sandbox.root, sandbox.projectFolder)
  makeRepo(sandbox)
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await openTestsTab(page)
    await settle(page)
    await layoutReport(page, 'explorer-tabs-tests', ['.files-modes-row', '.files-modes', '#files-modes-more', '.files-mode'])
    await page.locator('.files-modes-row').screenshot({ path: join(OUT, 'app-explorer-tabs-tests-1024x728.png'), animations: 'disabled' })

    await openHistoryTab(page)
    await settle(page)
    await layoutReport(page, 'explorer-tabs-history', ['.files-modes-row', '.files-modes', '#files-modes-more', '.files-mode'])
    await page.locator('.files-modes-row').screenshot({ path: join(OUT, 'app-explorer-tabs-history-1024x728.png'), animations: 'disabled' })
  } finally {
    await closeApp(app)
  }
})

// ---------- History ----------

for (const size of SIZES) {
  test(`History timeline and diff in the editor area at ${size.name}`, async () => {
    test.setTimeout(180_000)
    const sandbox = createSandbox()
    const repo = makeRepo(sandbox)
    const { app, page } = await launchApp(sandbox)
    try {
      await page.setViewportSize({ width: size.width, height: size.height })
      await openFileA(page)
      await editor(page).click()
      await page.keyboard.press('e')
      await page.keyboard.press('Control+End')
      await page.keyboard.type('// first edit')
      await page.keyboard.press('Control+s')
      await expect.poll(() => diskText(repo, 'src/a.ts')).toContain('// first edit')
      await page.keyboard.type(' and more')
      await page.keyboard.press('Control+s')
      await expect.poll(() => diskText(repo, 'src/a.ts')).toContain('and more')

      await openHistoryTab(page)
      await expect(page.locator('#files-history-file')).toHaveText('a.ts')
      await expect(page.locator('.files-history-item[data-source="you"]')).toHaveCount(2)
      await expect(page.locator('.files-history-item[data-source="git"]')).toHaveCount(1)
      await settle(page)
      await layoutReport(page, 'history-timeline', ['#files-history', '.files-history-item', '.files-modes-row'])
      await shot(page, 'app-history-timeline', size.name)

      await page.locator('.files-history-item[data-source="you"]').nth(1).click()
      await expect(page.locator('#files-history-diff')).toContainText('and more')
      await expect(page.locator('.files-history-line.del')).toContainText('// first edit')
      await settle(page)
      await layoutReport(page, 'history-diff', ['#files-history-view', '#files-history-diff', '#files-history-restore', '#files-history-compare', '#files-history-close'])
      await shot(page, 'app-history-diff', size.name)
    } finally {
      await closeApp(app)
    }
  })
}

// ---------- Merge (editor-area view) ----------

for (const size of SIZES) {
  test(`Three-way merge view with its action bar at ${size.name}`, async () => {
    test.setTimeout(180_000)
    const sandbox = createSandbox()
    const repo = makeRepo(sandbox)
    const { app, page } = await launchApp(sandbox)
    try {
      await page.setViewportSize({ width: size.width, height: size.height })
      await openFileA(page)
      await editor(page).click()
      await page.keyboard.press('e')
      await page.keyboard.press('Control+Home')
      await page.keyboard.type('// mine ')
      await expect(page.locator('.files-tab.active')).toHaveClass(/dirty/)
      writeFileSync(join(repo, 'src', 'a.ts'), A_TS.replace('one = 1', 'one = 2'))
      await expect(page.locator('#files-conflict')).toBeVisible({ timeout: 10_000 })
      await page.locator('#files-merge').click()
      await expect(page.getByRole('region', { name: 'Merge a.ts' })).toContainText('a.ts changed on disk while you had unsaved edits')
      await expect(page.locator('.files-stage-overlay #files-merge-view')).toBeVisible()
      await settle(page)
      await layoutReport(page, 'merge', ['.files-stage-overlay #files-merge-view', '#files-merge-result', '#files-merge-complete', '#files-merge-cancel', '#files-merge-edit', '#files-merge-all-mine', '#files-merge-count'])
      await shot(page, 'app-history-merge', size.name)
    } finally {
      await closeApp(app)
    }
  })
}

// ---------- Profiler ----------

function profilerStub(root: string): string {
  const stub = join(root, 'profiler-stub')
  cpSync(PROFILER_FIXTURES, stub, { recursive: true })
  writeFileSync(join(stub, 'missing.txt'), '')
  return stub
}

async function openProfilerTab(page: Page): Promise<void> {
  if (!(await page.locator('#files-mode-profiler').isVisible())) {
    await page.locator('#files-modes-more').click()
    await page.getByRole('menuitem', { name: 'Profiler' }).click()
  } else await page.locator('#files-mode-profiler').click()
  await expect(page.locator('#files-profiler')).toBeVisible()
}

for (const size of SIZES) {
  test(`Profiler counters, flame graph, hot spots and heap diff at ${size.name}`, async () => {
    test.setTimeout(180_000)
    const sandbox = createSandbox()
    const stub = profilerStub(sandbox.root)
    mkdirSync(join(sandbox.projectFolder, 'src'), { recursive: true })
    writeFileSync(join(sandbox.projectFolder, 'src', 'OrderService.cs'), 'namespace Shop.Orders;\n\npublic class OrderService\n{\n    public int Pad() => 1;\n\n    public Order Load(Guid id)\n    {\n        return null;\n    }\n}\n')
    const { app, page } = await launchApp(sandbox, { DAWSHA_PROFILER_STUB: stub, DAWSHA_PROFILER_EXPORT_TO: join(sandbox.root, 'exported-trace.json') })
    const stage = '#files-prof-overlay'
    try {
      await page.setViewportSize({ width: size.width, height: size.height })
      await page.locator('#files-button').click()
      await openProfilerTab(page)
      await page.locator('#files-prof-counters-open').click()
      await expect(page.locator('#files-prof-kpi-cpu')).not.toHaveText('–', { timeout: 15_000 })
      await settle(page)
      await layoutReport(page, 'profiler-counters', [stage, '#files-prof-stage', '.prof-plot', '#files-prof-kpi-cpu'])
      await shot(page, 'app-profiler-counters', size.name)

      await page.locator('#files-prof-close').click()
      await expect(page.locator(stage)).toHaveCount(0)
      await page.locator('#files-prof-record').click()
      await expect(page.locator('#files-prof-recording')).toContainText('Shop.Api')
      await page.locator('#files-prof-stop').click()
      await expect(page.locator('#files-prof-canvas')).toBeVisible()
      await expect(page.locator('#files-prof-info')).toContainText('Select a frame')
      await settle(page)
      await layoutReport(page, 'profiler-flame', [stage, '#files-prof-stage', '#files-prof-canvas', '#files-prof-canvas-wrap', '#files-prof-info'])
      await shot(page, 'app-profiler-flame', size.name)

      await page.locator('#files-prof-tab-hot').click()
      await expect(page.locator('[data-hot="Shop.Orders.OrderService.Load(Guid)"]')).toContainText('40.0 ms')
      await settle(page)
      await layoutReport(page, 'profiler-hot', [stage, '#files-prof-stage', '[data-hot]'])
      await shot(page, 'app-profiler-hot', size.name)

      await page.locator('#files-prof-close').click()
      await page.locator('#files-prof-heap-snap').click()
      await expect(page.locator('#files-prof-heap-note')).toContainText('second snapshot')
      await page.locator('#files-prof-heap-take').click()
      await expect(page.locator('#files-prof-heap-delta')).toContainText('+18.4 MB')
      await expect(page.locator('[data-type="Shop.Orders.OrderLine"]')).toContainText('+12,480')
      await settle(page)
      await layoutReport(page, 'profiler-heap', [stage, '#files-prof-stage', '[data-type]', '#files-prof-heap-delta'])
      await shot(page, 'app-profiler-heap', size.name)
    } finally {
      await closeApp(app)
    }
  })
}
