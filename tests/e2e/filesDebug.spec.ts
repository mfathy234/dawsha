import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'
import { openView } from './support/rail'
import { put, runGo, writeDebuggable } from './support/debugFixture'
import { editorOf } from './support/editorPage'

const FAKE = { DAWSHA_FAKE_DAP: '1' }
const HIT = join(tmpdir(), 'dawsha-fake-hit')

async function openProgram(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1024, height: 728 })
  await page.locator('#files-button').click()
  const row = page.locator('.files-row[data-path="src/Program.cs"]')
  await expect(async () => {
    if (!(await row.isVisible())) await page.locator('.files-row[data-path="src"]').click()
    await expect(row).toBeVisible({ timeout: 1500 })
  }).toPass({ timeout: 20_000 })
  await row.click()
  await expect(editorOf(page).content).toBeVisible()
  await openView(page, 'debug')
}

async function breakOn(page: Page, line: number): Promise<void> {
  await editorOf(page).line(line - 1).click()
  await page.keyboard.press('F9')
  await expect(page.locator(`[data-bp="src/Program.cs:${line}"]`)).toBeVisible()
}

async function startAndPause(page: Page): Promise<void> {
  await page.locator('#dbg-start').click()
  await expect(page.locator('#dbg-pause')).toBeVisible({ timeout: 30_000 })
  writeFileSync(HIT, '')
  await expect(page.locator('#dbg-continue')).toBeVisible({ timeout: 15_000 })
}

test('F9 sets breakpoints that survive a restart of the app, and Remove all names the count', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  writeDebuggable(sandbox.projectFolder)
  let launched = await launchApp(sandbox, FAKE)
  try {
    await openProgram(launched.page)
    await breakOn(launched.page, 5)
    await breakOn(launched.page, 9)
    await expect(launched.page.locator('#dbg-section-bps .dbg-count')).toHaveText('2')
    await launched.page.locator('[data-bp="src/Program.cs:9"] input[type="checkbox"]').uncheck()
  } finally {
    await closeApp(launched.app)
  }
  launched = await launchApp(sandbox, FAKE)
  try {
    const { page } = launched
    await openProgram(page)
    await expect(page.locator('[data-bp="src/Program.cs:5"]')).toBeVisible()
    await expect(page.locator('[data-bp="src/Program.cs:9"] input[type="checkbox"]')).not.toBeChecked()
    await page.locator('#dbg-remove-all').click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm.locator('[data-confirm]')).toHaveText('Remove 2 breakpoints')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('[data-bp]')).toHaveCount(2)
    await page.locator('#dbg-remove-all').click()
    await page.getByRole('alertdialog').locator('[data-confirm]').click()
    await expect(page.locator('[data-bp]')).toHaveCount(0)
  } finally {
    await closeApp(launched.app)
  }
})

test('a session stops on a breakpoint: call stack pages, variables page and expand, watch, console, stepping, continue and stop', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  writeDebuggable(sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, FAKE)
  try {
    await openProgram(page)
    await breakOn(page, 5)
    await startAndPause(page)
    await expect(page.locator('.dbg-frame.current')).toContainText('OrdersController.Get')
    await expect(page.locator('.dbg-frame.current')).toContainText('Program.cs:5')
    await expect(page.locator('.dbg-frame')).toHaveCount(20)
    await expect(page.locator('#dbg-more-frames')).toHaveText('Load more (5 left)')
    await page.locator('#dbg-more-frames').click()
    await expect(page.locator('.dbg-frame')).toHaveCount(25)

    const rows = page.locator('#dbg-section-vars .dbg-var')
    await expect(rows).toHaveCount(100)
    await page.locator('#dbg-section-vars .dbg-more').last().click()
    await expect(rows).toHaveCount(150)
    await expect(page.locator('.dbg-var[data-name="big"] .dbg-var-cut')).toBeVisible()
    await page.getByRole('button', { name: 'Expand order' }).click()
    await expect(page.locator('.dbg-var[data-name="Id"]')).toBeVisible()

    await page.locator('#dbg-watch-input').fill('1+1')
    await page.keyboard.press('Enter')
    await expect(page.locator('.dbg-watch-row[data-expression="1+1"]')).toContainText('2')

    await page.locator('#files-ptab-debug-console').click()
    await page.locator('#debug-repl').fill('1+1')
    await page.keyboard.press('Enter')
    await expect(page.locator('#files-debug-console')).toContainText('> 1+1')
    await expect(page.locator('#files-debug-console .dbg-out')).toContainText(/2\n/)

    await page.locator('#dbg-step-over').click()
    await expect(page.locator('.dbg-frame.current')).toContainText('Program.cs:6')
    await page.keyboard.press('F10')
    await expect(page.locator('.dbg-frame.current')).toContainText('Program.cs:7')
    await page.keyboard.press('F11')
    await expect(page.locator('.dbg-frame.current')).toContainText('Program.cs:8')
    await page.keyboard.press('Shift+F11')
    await expect(page.locator('.dbg-frame.current')).toContainText('Program.cs:9')
    await page.screenshot({ path: 'test-results/screens/debug-paused.png' })

    await page.locator('#dbg-continue').click()
    await expect(page.locator('#dbg-pause')).toBeVisible()
    await expect(page.locator('.dbg-frame')).toHaveCount(0)
    await page.locator('#dbg-stop').click()
    await expect(page.locator('#dbg-start')).toBeVisible()
  } finally {
    await closeApp(app)
  }
})

test('saving while debugging shows Restart to apply in the view and on the run bar, and restarting clears it', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  writeDebuggable(sandbox.projectFolder)
  const { app, page } = await launchApp(sandbox, FAKE)
  try {
    await openProgram(page)
    await page.locator('#dbg-start').click()
    await expect(page.locator('#dbg-pause')).toBeVisible({ timeout: 30_000 })
    await editorOf(page).line(2).click()
    await page.keyboard.press('e')
    await page.keyboard.type('// edit')
    await page.keyboard.press('Control+s')
    await expect(page.locator('#dbg-restart-banner')).toContainText('Restart to apply')
    await expect(page.locator('#run-restart-apply')).toBeVisible()
    await page.locator('#dbg-restart-later').click()
    await expect(page.locator('#dbg-restart-banner')).toHaveCount(0)
    await expect(page.locator('#run-restart-apply')).toBeVisible()
    await page.locator('#run-restart-apply').click()
    await expect(page.locator('#run-restart-apply')).toHaveCount(0)
    await expect(page.locator('#dbg-pause')).toBeVisible({ timeout: 30_000 })
  } finally {
    await closeApp(app)
  }
})

const hasDotnet = ((): boolean => {
  try { execFileSync('dotnet', ['--version'], { stdio: 'ignore' }); return true } catch { return false }
})()

function writeDotnet(root: string, broken: boolean): void {
  put(root, 'Shop.Api/Shop.Api.csproj', '<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net10.0</TargetFramework></PropertyGroup></Project>')
  put(root, 'Shop.Api/Program.cs', broken ? 'System.Console.WriteLine("hi")\nint x = ;\n' : 'System.Console.WriteLine("hi");\n')
}

test('a failed build lists its errors on the run bar and in the app output, and a click opens the file', async () => {
  test.skip(!hasDotnet, 'needs the dotnet SDK')
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  writeDotnet(sandbox.projectFolder, true)
  const { app, page } = await launchApp(sandbox, FAKE)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await expect(page.locator('#run-config')).toContainText('Shop.Api')
    await runGo(page)
    await expect(page.locator('#run-failure')).toContainText('Build failed', { timeout: 120_000 })
    await page.locator('#run-failure .run-link').click()
    const problem = page.locator('#files-debug-run-0 .dbg-problem').first()
    await expect(problem).toContainText('Program.cs')
    await problem.click()
    await expect(page.locator('.files-tab.active')).toContainText('Program.cs')
  } finally {
    await closeApp(app)
  }
})

test('without the .NET debugger the Debug view offers a download with its size and carries on once it is installed', async () => {
  test.skip(!hasDotnet, 'needs the dotnet SDK')
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  writeDotnet(sandbox.projectFolder, false)
  const { app, page } = await launchApp(sandbox, { DAWSHA_FAKE_TOOLCHAIN_MISSING: '1' })
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await expect(page.locator('#run-config')).toContainText('Shop.Api')
    await page.locator('#run-debug').click()
    await expect(page.locator('#dbg-missing')).toContainText('debugger is not installed', { timeout: 90_000 })
    await expect(page.locator('#dbg-missing')).toContainText(/\d+(\.\d)? MB/)
    await expect(page.locator('#run-missing')).toContainText('Debugger not installed')
    await page.locator('#dbg-not-now').click()
    await expect(page.locator('#dbg-missing')).toHaveCount(0)
    await page.locator('#run-debug').click()
    await page.locator('#dbg-install').click()
    await expect(page.locator('#dbg-missing')).toHaveCount(0, { timeout: 60_000 })
    await page.keyboard.press('Shift+F5')
  } finally {
    await closeApp(app)
  }
})

test('clicking the gutter sets a breakpoint that is drawn in the editor and restored after a restart', async () => {
  test.setTimeout(180_000)
  const sandbox = createSandbox()
  writeDebuggable(sandbox.projectFolder)
  let launched = await launchApp(sandbox, FAKE)
  try {
    await openProgram(launched.page)
    const editor = editorOf(launched.page)
    await editor.gutterCell(5).click()
    await expect(editor.gutterMarker('breakpoint')).toHaveCount(1)
    await expect(launched.page.locator('[data-bp="src/Program.cs:5"]')).toBeVisible()
  } finally {
    await closeApp(launched.app)
  }
  launched = await launchApp(sandbox, FAKE)
  try {
    await openProgram(launched.page)
    const editor = editorOf(launched.page)
    await expect(editor.gutterMarker('breakpoint')).toHaveCount(1)
    await editor.gutterCell(5).click()
    await expect(editor.gutterMarker('breakpoint')).toHaveCount(0)
  } finally {
    await closeApp(launched.app)
  }
})
