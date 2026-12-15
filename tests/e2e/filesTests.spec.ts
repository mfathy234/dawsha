import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const FIXTURES = join(__dirname, '../unit/fixtures/testing')
const CS = 'tests/Shop.Api.Tests/OrdersControllerTests.cs'
const CS_TEXT = 'namespace Shop.Api.Tests;\n\npublic class OrdersControllerTests\n{\n    [Fact]\n    public void Get_returns_order()\n    {\n    }\n\n    [Fact]\n    public void Get_sums_line_totals()\n    {\n        Assert.Equal(124.00m, 81.50m);\n    }\n}\n'
const SUMS_LINE = 11

function fixtureProject(root: string, folder: string): string {
  const stub = join(root, 'test-stub')
  cpSync(FIXTURES, stub, { recursive: true })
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

const runsLog = (stub: string): string => (existsSync(join(stub, 'runs.log')) ? readFileSync(join(stub, 'runs.log'), 'utf8') : '')
async function openTestsTab(page: Page): Promise<void> {
  if (!(await page.locator('#files-mode-tests').isVisible())) {
    await expect(page.locator('#files-modes-more')).toBeVisible()
    await page.locator('#files-modes-more').click()
    await page.getByRole('menuitem', { name: 'Tests' }).click()
  } else await page.locator('#files-mode-tests').click()
  await expect(page.locator('#files-tests')).toBeVisible()
}

const rows = (page: Page) => page.locator('.tests-row[data-kind="test"]')

test('Tests lists tests on Refresh, runs them, shows failures and runs one test with a name filter', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await openTestsTab(page)
    await expect(page.locator('#files-tests')).toBeVisible()
    await expect(page.locator('#tests-tree')).toHaveAttribute('data-empty', /No tests yet/)
    expect(runsLog(stub)).toBe('')

    await page.locator('#tests-refresh').click()
    await expect(rows(page)).toHaveCount(7)
    await expect(page.locator('#tests-count')).toHaveText('7 tests')
    expect(runsLog(stub)).toContain('--list-tests')
    await expect(page.locator('.tests-row[data-test-id$="Get_sums_line_totals"]')).toHaveAttribute('data-status', 'none')

    await page.locator('#tests-filter').fill('sums')
    await expect(rows(page)).toHaveCount(2)
    await page.locator('#tests-filter').fill('')
    await expect(rows(page)).toHaveCount(7)

    await page.locator('#tests-run-all').click()
    await expect(page.locator('#tests-summary')).toContainText('2 skipped')
    await expect(page.locator('#tests-pass')).toHaveText('3')
    await expect(page.locator('#tests-fail')).toHaveText('3')
    const failing = page.locator('.tests-row[data-test-id$="OrdersControllerTests.Get_sums_line_totals"]')
    await expect(failing).toHaveAttribute('data-status', 'fail')
    writeFileSync(join(stub, 'runs.log'), '')
    await failing.click()
    await expect.poll(() => runsLog(stub)).toContain('--filter FullyQualifiedName~Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals')
    await expect(page.locator('#tests-detail')).toContainText('Expected')
    await expect(page.locator('#tests-detail')).toContainText('124.00')
    await expect(page.locator('#tests-detail')).toContainText('81.50')
    await expect(page.locator('#tests-detail')).toContainText('OrdersControllerTests.cs:14')
    await expect(page.locator('#tests-run-all')).toBeEnabled()

    await page.locator('#files-run-toggle').click()
    await page.locator('#files-ptab-test-results').click()
    await expect(page.locator('#files-test-results')).toContainText('Failed Get_sums_line_totals')
    await expect(page.locator('#files-test-results')).toContainText('Expected: 124.00')
    await expect(page.locator('#files-test-results')).toContainText('3 passed, 3 failed, 2 skipped')
    expect((await page.locator('#files-panel-body').boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(160)
    const cut = await page.locator('.tests-row[data-kind="test"]').evaluateAll((els) => els.filter((row) => { const name = row.querySelector<HTMLElement>('.tests-name')!; const ms = row.querySelector<HTMLElement>('.tests-ms')!; return name.scrollHeight > name.clientHeight + 1 || name.scrollWidth > name.clientWidth + 1 || ms.getBoundingClientRect().right > row.getBoundingClientRect().right + 0.5 || (ms.textContent !== '' && ms.scrollWidth > ms.clientWidth + 1) }).length)
    expect(cut).toBe(0)
    expect(await page.locator('#tests-tree').evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0)
    await expect(failing).toHaveAttribute('title', /Get_sums_line_totals/)

    writeFileSync(join(stub, 'runs.log'), '')
    await failing.hover()
    await failing.getByRole('button', { name: /^Run / }).click()
    await expect.poll(() => runsLog(stub)).toContain('--filter FullyQualifiedName~Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals')
    await expect(page.locator('#tests-run-all')).toBeEnabled()
    await expect(page.locator('#tests-run-failed')).toBeEnabled()
  } finally { await closeApp(app) }
})

test('the gutter marks each test, shows the failure under its line and coverage follows the toggle', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  const snapshot = () => page.evaluate(() => (window as unknown as { __dawshaTestGutter?: unknown }).__dawshaTestGutter) as Promise<{ path: string; tests: Array<{ line: number; kind: string }>; coverage: Array<{ line: number; kind: string }>; zones: string[]; failures: string[] } | undefined>
  try {
    await page.locator('#files-button').click()
    await openTestsTab(page)
    await page.locator('#tests-refresh').click()
    await expect(rows(page)).toHaveCount(7)
    await page.locator('#files-mode-files').click()
    for (const path of ['tests', 'tests/Shop.Api.Tests', CS]) await page.locator(`.files-row[data-path="${path}"]`).click()
    await openTestsTab(page)
    await expect.poll(async () => (await snapshot())?.tests.map((t) => `${t.line}:${t.kind}`)).toEqual([`6:test-run`, `${SUMS_LINE}:test-run`])

    await page.locator('#tests-coverage').click()
    await expect(page.locator('#tests-coverage')).toHaveAttribute('aria-pressed', 'true')
    await page.locator('#tests-run-all').click()
    await expect(page.locator('#tests-fail')).toHaveText('3')
    await expect.poll(async () => (await snapshot())?.tests.map((t) => `${t.line}:${t.kind}`)).toEqual([`6:test-pass`, `${SUMS_LINE}:test-fail`])
    await expect.poll(async () => (await snapshot())?.failures).toEqual(['Get_sums_line_totals'])
    expect(runsLog(stub)).toContain('XPlat Code Coverage')

    await page.locator('#files-mode-files').click()
    await page.locator('.files-row[data-path="src"]').click()
    await page.locator('.files-row[data-path="src/Shop.Api"]').click()
    await page.locator('.files-row[data-path="src/Shop.Api/OrdersController.cs"]').click()
    await openTestsTab(page)
    await expect(page.locator('#tests-count')).toContainText('67% of lines')
    await expect.poll(async () => (await snapshot())?.coverage).toEqual([{ line: 10, kind: 'coverage-hit' }, { line: 11, kind: 'coverage-partial' }, { line: 12, kind: 'coverage-miss' }])

    await page.locator('#tests-coverage').click()
    await expect.poll(async () => (await snapshot())?.coverage).toEqual([])
  } finally { await closeApp(app) }
})

test('rerun on save reruns the tests of the saved file and the setting is remembered', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.locator('#files-button').click()
    await openTestsTab(page)
    await page.locator('#tests-refresh').click()
    await expect(rows(page)).toHaveCount(7)
    await expect(page.locator('#tests-hint')).toContainText('Off.')
    await page.locator('#tests-rerun').click()
    await expect(page.locator('#tests-rerun')).toHaveAttribute('aria-checked', 'true')
    writeFileSync(join(stub, 'runs.log'), '')
    writeFileSync(join(sandbox.projectFolder, CS), `${CS_TEXT}// saved\n`)
    await expect.poll(() => runsLog(stub), { timeout: 20_000 }).toContain('--filter FullyQualifiedName~Shop.Api.Tests.OrdersControllerTests.Get_returns_order')
    await expect(page.locator('#tests-message')).toContainText(`Ran 2 tests in ${CS}`)
    await expect.poll(() => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8')).filesTesting?.rerunOnSave, { timeout: 10_000 }).toBe(true)
  } finally { await closeApp(app) }
})

test('rerun on save says whether coverage or the last run picked the tests', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  const source = join(sandbox.projectFolder, 'src/Shop.Api/OrdersController.cs')
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.locator('#files-button').click()
    await openTestsTab(page)
    await page.locator('#tests-refresh').click()
    await expect(rows(page)).toHaveCount(7)
    await page.locator('#tests-rerun').click()
    await page.locator('#tests-run-all').click()
    await expect(page.locator('#tests-fail')).toHaveText('3')
    writeFileSync(source, `${readFileSync(source, 'utf8')}// one\n`)
    await expect(page.locator('#tests-message')).toContainText('No coverage data for src/Shop.Api/OrdersController.cs', { timeout: 20_000 })
    await expect(page.locator('#tests-run-all')).toBeEnabled()
    await page.locator('#tests-coverage').click()
    await page.locator('#tests-run-all').click()
    await expect(page.locator('#tests-run-all')).toBeEnabled()
    await expect.poll(() => runsLog(stub)).toContain('XPlat Code Coverage')
    writeFileSync(source, `${readFileSync(source, 'utf8')}// two\n`)
    await expect(page.locator('#tests-message')).toContainText('that cover src/Shop.Api/OrdersController.cs', { timeout: 20_000 })
  } finally { await closeApp(app) }
})

async function tabRowProblems(page: Page): Promise<string[]> {
  return page.locator('.files-modes').evaluate((list) => {
    const bad: string[] = []
    const box = list.getBoundingClientRect()
    const items = Array.from(list.querySelectorAll<HTMLElement>('.files-mode')).filter((tab) => !tab.hidden)
    let previousRight = box.left
    for (const tab of items) {
      const rect = tab.getBoundingClientRect()
      const name = tab.id || tab.textContent || 'tab'
      if (tab.scrollWidth > tab.clientWidth) bad.push(`${name} clips its label`)
      if (rect.left < box.left - 0.5 || rect.right > box.right + 0.5) bad.push(`${name} is outside the tab row`)
      if (rect.left < previousRight - 0.5) bad.push(`${name} overlaps the tab before it`)
      previousRight = rect.right
    }
    return bad
  })
}

async function selectView(page: Page, id: string, label: string): Promise<void> {
  if (await page.locator(`#files-mode-${id}`).isVisible()) await page.locator(`#files-mode-${id}`).click()
  else {
    await page.locator('#files-modes-more').click()
    await page.getByRole('menuitem', { name: label }).click()
  }
  const tab = page.locator(`#files-mode-${id}`)
  if (!(await tab.isVisible())) await expect(page.locator('#files-modes-more')).toHaveAttribute('aria-label', new RegExp(label))
}

test('the Explorer tab row keeps every tab and the More button inside the row at 1024 and 1440', async () => {
  test.setTimeout(90_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.locator('#files-button').click()
    for (const width of [1024, 1440]) {
      await page.setViewportSize({ width, height: 800 })
      await expect(page.locator('#files-mode-files')).toBeVisible()
      await expect.poll(() => tabRowProblems(page)).toEqual([])
      const views = [['tests', 'Tests'], ...((await page.locator('#files-mode-history').count()) ? [['history', 'History']] : [])]
      for (const [id, label] of views) {
        await selectView(page, id, label)
        await expect.poll(() => tabRowProblems(page)).toEqual([])
      }
      await page.locator('#files-mode-files').click()
    }
  } finally { await closeApp(app) }
})

test('views that do not fit the Explorer tab row move into a More menu', async () => {
  test.setTimeout(90_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.setViewportSize({ width: 700, height: 700 })
    await page.locator('#files-button').click()
    await expect(page.locator('#files-modes-more')).toBeVisible()
    await openTestsTab(page)
    await expect(page.locator('#files-modes-more')).toHaveAttribute('aria-label', /Tests/)
    await expect(page.locator('#files-mode-review')).toBeVisible()
  } finally { await closeApp(app) }
})

test('a failed runner shows why instead of an empty tree', async () => {
  test.setTimeout(90_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  writeFileSync(join(stub, 'fail.txt'), 'dotnet was not found on this computer.')
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.locator('#files-button').click()
    await openTestsTab(page)
    await page.locator('#tests-run-all').click()
    await expect(page.locator('#tests-message')).toContainText('dotnet was not found')
  } finally { await closeApp(app) }
})
