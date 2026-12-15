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
const rows = (page: Page) => page.locator('.tests-row[data-kind="test"]')

test('Tests lists tests on Refresh, runs them, shows failures and runs one test with a name filter', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const stub = fixtureProject(sandbox.root, sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await page.locator('#files-mode-tests').click()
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
    await failing.click()
    await expect(page.locator('#tests-detail')).toContainText('Expected')
    await expect(page.locator('#tests-detail')).toContainText('124.00')
    await expect(page.locator('#tests-detail')).toContainText('81.50')
    await expect(page.locator('#tests-detail')).toContainText('OrdersControllerTests.cs:14')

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
    await page.locator('#files-mode-tests').click()
    await page.locator('#tests-refresh').click()
    await expect(rows(page)).toHaveCount(7)
    await page.locator('.tests-row[data-test-id$="OrdersControllerTests.Get_sums_line_totals"]').click()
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
    await page.locator('#files-mode-tests').click()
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
    await page.locator('#files-mode-tests').click()
    await page.locator('#tests-refresh').click()
    await expect(rows(page)).toHaveCount(7)
    await expect(page.locator('#tests-hint')).toContainText('Off.')
    await page.locator('#tests-rerun').click()
    await expect(page.locator('#tests-rerun')).toHaveAttribute('aria-checked', 'true')
    writeFileSync(join(stub, 'runs.log'), '')
    writeFileSync(join(sandbox.projectFolder, CS), `${CS_TEXT}// saved\n`)
    await expect.poll(() => runsLog(stub), { timeout: 20_000 }).toContain('--filter FullyQualifiedName~Shop.Api.Tests.OrdersControllerTests.Get_returns_order')
    await expect.poll(() => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8')).filesTesting?.rerunOnSave, { timeout: 10_000 }).toBe(true)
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
    await page.locator('#files-mode-tests').click()
    await page.locator('#tests-run-all').click()
    await expect(page.locator('#tests-message')).toContainText('dotnet was not found')
  } finally { await closeApp(app) }
})
