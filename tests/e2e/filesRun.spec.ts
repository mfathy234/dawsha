import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'
import { occupy, put, runGo, writeRunConfigs } from './support/debugFixture'

async function openFiles(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1024, height: 728 })
  await page.locator('#files-button').click()
  await expect(page.locator('#files-runbar')).toBeVisible()
}

async function pick(page: Page, name: string): Promise<void> {
  // The menu shows what was found when it opened; on a slow machine the list can still be loading, so open it again.
  const item = page.getByRole('menuitem', { name: new RegExp(`^${name}`) })
  await expect(async () => {
    if (!(await page.getByRole('menu', { name: 'Run configuration' }).isVisible())) await page.locator('#run-config').click()
    if (!(await item.isVisible())) { await page.keyboard.press('Escape'); throw new Error(`${name} is not listed yet`) }
  }).toPass({ timeout: 30_000 })
  await item.click()
  await expect(page.locator('#run-config')).toContainText(name)
}

test('the run bar lists configurations by group, runs one, shows its address and time, and stops it', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  writeRunConfigs(sandbox.projectFolder, [{ name: 'web server', port: 4391 }])
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await expect(page.locator('#run-config')).toContainText('web server')
    await page.locator('#run-config').click()
    await expect(page.getByRole('menu', { name: 'Run configuration' })).toContainText('Custom')
    await page.keyboard.press('Escape')
    await expect(page.locator('#run-debug')).toBeDisabled()
    await expect(page.locator('#run-hot')).toBeDisabled()
    await runGo(page)
    // The app is a real process; on a busy CI runner it can take well over five seconds to start.
    await expect(page.locator('#run-app')).toContainText('web server', { timeout: 30_000 })
    await expect(page.locator('#run-app .run-url')).toHaveText('http://localhost:4391', { timeout: 30_000 })
    await expect(page.locator('#run-app .run-time')).toHaveText(/^\d\d:\d\d$/)
    await expect(page.locator('#files-ptab-debug-run-0')).toHaveText('Run: web server')
    await page.locator('#files-ptab-debug-run-0').click()
    await expect(page.locator('#files-debug-run-0')).toContainText('Listening on http://localhost:4391')
    const time = await page.locator('#run-app .run-time').textContent()
    await expect.poll(async () => page.locator('#run-app .run-time').textContent(), { timeout: 5000 }).not.toBe(time)
    await page.screenshot({ path: 'test-results/screens/run-bar-running.png' })

    const startedBefore = await page.evaluate(async () => Math.max(...(await (window as unknown as { gridApi: { debug: { apps(): Promise<Array<{ startedAt: number }>> } } }).gridApi.debug.apps()).map((entry) => entry.startedAt)))
    await page.getByRole('button', { name: 'Restart (Ctrl+Shift+F5)' }).click()
    await expect.poll(() => page.evaluate(async () => Math.max(...(await (window as unknown as { gridApi: { debug: { apps(): Promise<Array<{ startedAt: number }>> } } }).gridApi.debug.apps()).map((entry) => entry.startedAt))), { timeout: 20_000 }).toBeGreaterThan(startedBefore)
    await expect(page.locator('#files-debug-run-0')).toContainText('Listening on http://localhost:4391')
    await page.getByRole('button', { name: 'Stop (Shift+F5)' }).click()
    await expect(page.locator('#run-app')).toHaveCount(0, { timeout: 20_000 })
    await expect(page.locator('#files-ptab-debug-run-0')).toHaveCount(0, { timeout: 20_000 })
  } finally {
    await closeApp(app)
  }
})

test('two apps run together: the N running menu stops one or all and opens an app output', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  writeRunConfigs(sandbox.projectFolder, [{ name: 'api', port: 4393 }, { name: 'web', port: 4394 }])
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await pick(page, 'api')
    await runGo(page)
    await expect(page.locator('#run-app')).toContainText('api')
    await pick(page, 'web')
    await runGo(page)
    await expect(page.locator('#run-app')).toContainText('web')
    await expect(page.locator('#run-multi')).toHaveText(/2 running/)
    await expect(page.locator('#files-ptab-debug-run-0')).toHaveText('Run: api')
    await expect(page.locator('#files-ptab-debug-run-1')).toHaveText('Run: web')

    await page.locator('#run-multi').click()
    await page.getByRole('menuitem', { name: 'Open output of api' }).click()
    await expect(page.locator('#files-debug-run-0')).toBeVisible()
    await expect(page.locator('#files-debug-run-0')).toContainText('Listening on http://localhost:4393')

    await page.locator('#run-multi').click()
    await page.getByRole('menuitem', { name: 'Stop api' }).click()
    await expect(page.locator('#run-multi')).toHaveCount(0, { timeout: 20_000 })
    await expect(page.locator('#run-app')).toContainText('web')

    await pick(page, 'api')
    await runGo(page)
    await expect(page.locator('#run-multi')).toHaveText(/2 running/)
    await page.locator('#run-multi').click()
    await page.getByRole('menuitem', { name: 'Stop all' }).click()
    await expect(page.locator('#run-app')).toHaveCount(0, { timeout: 20_000 })
  } finally {
    await closeApp(app)
  }
})

test('a port that is already in use is reported with the owner, and Use port N+1 starts on the next port', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const port = 4411
  const blocker = await occupy(port)
  writeRunConfigs(sandbox.projectFolder, [{ name: 'busy', port }])
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await runGo(page)
    await expect(page.locator('#run-failure')).toContainText(`Port ${port} is in use`)
    await expect(page.locator('#run-free-port')).toBeVisible()
    await page.screenshot({ path: 'test-results/screens/run-bar-port.png' })
    await page.locator('#run-next-port').click()
    await expect(page.locator('#run-app')).toContainText('busy')
    await expect(page.locator('#run-app .run-url')).toHaveText(`http://localhost:${port + 1}`)
  } finally {
    blocker.close()
    await closeApp(app)
  }
})

test('Stop that process names the program in its confirmation and does nothing when cancelled', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const port = 4421
  const blocker = await occupy(port)
  writeRunConfigs(sandbox.projectFolder, [{ name: 'busy', port }])
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await runGo(page)
    await expect(page.locator('#run-failure')).toContainText(`Port ${port} is in use`)
    await page.locator('#run-free-port').click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText(`port ${port}`)
    await expect(confirm.locator('[data-confirm]')).toHaveText(/^Stop .+/)
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('#run-failure')).toBeVisible()
  } finally {
    blocker.close()
    await closeApp(app)
  }
})

test('Add configuration saves a custom command to .dawsha/run.json and the Run bar can start it', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  writeRunConfigs(sandbox.projectFolder, [{ name: 'api', port: 4431 }])
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await page.locator('#run-config').click()
    await page.getByRole('menuitem', { name: 'Add configuration...' }).click()
    const dialog = page.getByRole('dialog', { name: 'Add configuration' })
    await dialog.getByLabel('Name').fill('second')
    await dialog.getByLabel('Command').fill('node')
    await dialog.getByLabel('Arguments').fill('server.cjs 4432')
    await dialog.getByLabel('Address it listens on').fill('http://localhost:4432')
    await dialog.locator('#cfg-save').click()
    await expect(page.locator('#run-config')).toContainText('second')
    await runGo(page)
    await expect(page.locator('#run-app .run-url')).toHaveText('http://localhost:4432')
    await page.getByRole('button', { name: 'Stop (Shift+F5)' }).click()

    await page.locator('#run-config').click()
    await page.getByRole('menuitem', { name: 'Edit configurations...' }).click()
    await page.locator('#cfg-remove').click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm.locator('[data-confirm]')).toHaveText('Delete second')
    await confirm.locator('[data-confirm]').click()
    await expect(page.locator('#run-config')).not.toContainText('second')
  } finally {
    await closeApp(app)
  }
})

test('a configuration saved in .dawsha/run.json asks before it runs: first time, and again when the file changes it', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  writeRunConfigs(sandbox.projectFolder, [{ name: 'seed', port: 4441 }])
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await page.locator('#run-go').click()
    const trust = page.locator('#run-trust')
    await expect(trust).toContainText('node server.cjs 4441')
    await expect(trust).toContainText('Working folder')
    await expect(page.locator('.dialog [data-confirm]')).toHaveText('Trust and run seed')
    await page.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('#run-trust')).toHaveCount(0)
    await expect(page.locator('#run-app')).toHaveCount(0)
    expect(await page.evaluate(async () => (await (window as unknown as { gridApi: { debug: { apps(): Promise<unknown[]> } } }).gridApi.debug.apps()).length)).toBe(0)

    await runGo(page)
    await expect(page.locator('#run-app .run-url')).toHaveText('http://localhost:4441')
    await page.getByRole('button', { name: 'Stop (Shift+F5)' }).click()
    await expect(page.locator('#run-app')).toHaveCount(0, { timeout: 20_000 })

    await page.locator('#run-go').click()
    await expect(page.locator('#run-app')).toBeVisible({ timeout: 20_000 })
    await expect(page.locator('#run-trust')).toHaveCount(0)
    await page.getByRole('button', { name: 'Stop (Shift+F5)' }).click()
    await expect(page.locator('#run-app')).toHaveCount(0, { timeout: 20_000 })

    writeRunConfigs(sandbox.projectFolder, [{ name: 'seed', port: 4442 }])
    await page.locator('#run-go').click()
    await expect(page.locator('#run-trust')).toContainText('node server.cjs 4442')
    await expect(page.locator('.dialog')).toContainText('changed since you last trusted')
    await page.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('#run-app')).toHaveCount(0)
  } finally {
    await closeApp(app)
  }
})

test('editing a configuration in the app does not ask again, and a detected package.json script never asks', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  writeRunConfigs(sandbox.projectFolder, [{ name: 'seed', port: 4443 }])
  put(sandbox.projectFolder, 'package.json', JSON.stringify({ name: 'orders', private: true, scripts: { start: 'node server.cjs 4445' } }, null, 2))
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await pick(page, 'seed')
    await runGo(page)
    await expect(page.locator('#run-app')).toBeVisible({ timeout: 20_000 })
    await page.getByRole('button', { name: 'Stop (Shift+F5)' }).click()
    await expect(page.locator('#run-app')).toHaveCount(0, { timeout: 20_000 })

    await page.locator('#run-config').click()
    await page.getByRole('menuitem', { name: 'Edit configurations...' }).click()
    const dialog = page.getByRole('dialog', { name: 'Edit configuration' })
    await dialog.getByLabel('Arguments').fill('server.cjs 4444')
    await dialog.getByLabel('Address it listens on').fill('http://localhost:4444')
    await dialog.locator('#cfg-save').click()
    await page.locator('#run-go').click()
    await expect(page.locator('#run-app .run-url')).toHaveText('http://localhost:4444', { timeout: 20_000 })
    await expect(page.locator('#run-trust')).toHaveCount(0)
    await page.getByRole('button', { name: 'Stop (Shift+F5)' }).click()
    await expect(page.locator('#run-app')).toHaveCount(0, { timeout: 20_000 })

    await pick(page, 'orders: start')
    await page.locator('#run-go').click()
    await expect(page.locator('#run-app')).toBeVisible({ timeout: 20_000 })
    await expect(page.locator('#run-trust')).toHaveCount(0)
  } finally {
    await closeApp(app)
  }
})
