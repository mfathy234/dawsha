import { appendFileSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

test('a managed frontend opens its own output from the listener', async () => {
  const sandbox = createSandbox()
  const listener = createServer()
  const port = await new Promise<number>((resolve, reject) => {
    listener.once('error', reject)
    listener.listen(0, '127.0.0.1', () => {
      const address = listener.address()
      if (address && typeof address !== 'string') listener.close(() => resolve(address.port))
    })
  })
  writeFileSync(join(sandbox.projectFolder, 'package.json'), JSON.stringify({ scripts: { serve: 'node frontend.cjs' } }))
  writeFileSync(join(sandbox.projectFolder, 'frontend.cjs'),
    `require('http').createServer((_,res)=>res.end('ok')).listen(${port},'127.0.0.1',()=>console.log('Local: http://localhost:${port}/'))`)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.locator('#services-button').click()
    const view = page.locator('.services-view')
    const toggle = view.getByRole('button', { name: 'Run commands' })
    await toggle.click()
    await expect(view.locator('#svc-run-source')).toContainText('package.json')
    await view.locator('#svc-run-start').click()
    await expect(view.locator('#svc-run-output')).toContainText('localhost:' + port, { timeout: 20000 })
    await toggle.click()
    const row = view.locator('button.svc-row').filter({ hasText: ':' + port })
    await row.click({ timeout: 20000 })
    await expect(view.locator('.svc-log-context')).toContainText(':' + port, { timeout: 1200 })
    await expect(view.locator('.svc-lines')).toContainText('localhost:' + port)
    await expect(view.locator('.svc-tabs [aria-pressed=true]')).toHaveText('Overview')
    await view.getByRole('button', { name: 'View logs' }).click()
    await expect(view.locator('.svc-lines')).toContainText('localhost:' + port)
    await expect(view.locator('.svc-logs .select-menu-trigger').last()).toContainText('serve')
    await toggle.click()
    await view.locator('#svc-run-stop').click()
  } finally { await closeApp(app) }
})

test('external service follows a user-picked file in the lower log pane', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.projectFolder, 'ERRORLOG')
  writeFileSync(file, 'starting up\n')
  const server = createServer()
  for (let i = 0; i < 10; i++) {
    const port = 20000 + Math.floor(Math.random() * 20000)
    const ok = await new Promise<boolean>(resolve => {
      server.once('error', () => resolve(false))
      server.listen(port, '127.0.0.1', () => resolve(true))
    })
    if (ok) break
  }
  const address = server.address()
  if (!address || typeof address === 'string') throw new Error('No port')
  const { app, page } = await launchApp(sandbox)
  try {
    await app.evaluate(({ dialog }, path) => {
      dialog.showOpenDialog = (async () => ({ canceled: false, filePaths: [path] })) as typeof dialog.showOpenDialog
    }, file)
    await page.locator('#services-button').click()
    const view = page.locator('.services-view')
    await view.locator('button.svc-row').filter({ hasText: ':' + address.port }).click({ timeout: 15000 })
    await view.getByRole('button', { name: 'Attach log file', exact: true }).click()
    await expect(view.locator('.svc-lines')).toContainText('starting up')
    appendFileSync(file, 'ERROR connection refused\n')
    await expect(view.locator('.svc-lines')).toContainText('connection refused')
    await page.screenshot({ path: 'test-results/log-file.png' })
    await view.getByRole('button', { name: 'Detach', exact: true }).click()
    await expect(view.locator('.svc-lines')).not.toContainText('connection refused')
    await view.getByRole('button', { name: 'Project output' }).click()
    await expect(view.locator('.svc-logs')).toContainText('All project runs')
    await expect(view.locator('.svc-row[aria-pressed=true]')).toHaveCount(0)
  } finally { server.close(); await closeApp(app) }
})

test('Services opens beside HTTP and reuses the app menus', async () => {
  const sandbox = createSandbox()
  writeFileSync(join(sandbox.projectFolder, 'package.json'), JSON.stringify({ name: 'services-test', scripts: { dev: 'node fixture.cjs' } }))
  writeFileSync(join(sandbox.projectFolder, 'fixture.cjs'), "console.log('ready'); console.log('ERROR fixture-output')")
  writeFileSync(join(sandbox.projectFolder, '.env'), 'API_PORT=private-value\n' + Array.from({ length: 103 }, (_, i) => 'TEST_' + i + '=1').join('\n'))
  writeFileSync(join(sandbox.projectFolder, '.env.local'), 'LOCAL_ONLY=yes')
  const { app, page } = await launchApp(sandbox)
  try {
    await page.locator('#services-button').click()
    const view = page.locator('.services-view')
    await expect(view).toBeVisible()
    await expect(view.locator('.svc-body')).not.toContainText('Looking for local services')
    await view.getByRole('button', { name: 'Run commands' }).click()
    await expect(view.locator('#svc-run-source')).toContainText('package.json')
    await view.locator('#svc-run-start').click()
    await expect(view.locator('.svc-lines')).toContainText('fixture-output', { timeout: 30000 })
    await view.getByRole('button', { name: 'Run commands' }).click()
    await page.screenshot({ path: 'test-results/services.png' })
    await view.getByRole('button', { name: 'Logs', exact: true }).click()
    await view.locator('#service-level-trigger').click()
    await page.getByRole('option', { name: 'Errors' }).click()
    await expect(view.locator('#service-level-trigger')).toContainText('Errors')
    await expect(view.locator('.svc-lines')).not.toContainText('ready')
    await expect(view.locator('.svc-lines')).toContainText('fixture-output')
    await view.getByRole('button', { name: 'Environments' }).click()
    await expect(view.locator('table')).toContainText('API_PORT')
    await expect(view.locator('table')).not.toContainText('private-value')
    await view.getByRole('button', { name: 'Next', exact: true }).click()
    await expect(view.locator('tbody tr')).toHaveCount(5)
    await view.locator('.svc-head .select-menu-trigger').click()
    await page.getByRole('option', { name: 'Missing' }).click()
    await view.getByRole('button', { name: 'Run commands' }).click()
    await expect(view.locator('#svc-run-stop')).toBeDisabled()
    await expect(view.locator('#svc-run-output')).toBeEmpty()
    await view.getByRole('button', { name: 'Run commands' }).click()
    await page.setViewportSize({ width: 1024, height: 728 })
    for (const name of ['Containers', 'Ports', 'Overview']) {
      await view.getByRole('button', { name, exact: true }).click()
      await expect(view.locator('.svc-tabs [aria-pressed=true]')).toHaveText(name)
    }
    await page.locator('#sessions-button').click()
    await expect(view).toBeHidden()
  } finally { await closeApp(app) }
})
