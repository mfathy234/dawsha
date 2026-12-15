import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type ElectronApplication } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

const languageProcesses = (app: ElectronApplication): Promise<Array<{ name?: string; memory: number }>> =>
  app.evaluate(({ app: electron }) => electron.getAppMetrics().filter((metric) => metric.name === 'Dawsha Language').map((metric) => ({ name: metric.name, memory: metric.memory.workingSetSize })))

test('no language process runs until a file of that language opens, and the first diagnostics arrive in a few seconds', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  mkdirSync(join(sandbox.projectFolder, 'src'), { recursive: true })
  writeFileSync(join(sandbox.projectFolder, 'tsconfig.json'), JSON.stringify({ compilerOptions: { strict: true, noEmit: true }, include: ['src'] }))
  const text = "export const n: number = 'text'\n"
  writeFileSync(join(sandbox.projectFolder, 'src', 'bad.ts'), text)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    expect(await languageProcesses(app)).toHaveLength(0)
    await page.locator('#files-button').click()
    await page.locator('.files-row[data-path="src"]').click()
    await page.waitForTimeout(1500)
    expect(await languageProcesses(app)).toHaveLength(0)

    const started = Date.now()
    await page.evaluate(({ folder, text }) => {
      const w = window as unknown as { __diagnosticsAt?: number; gridApi: { lsp: { onDiagnostics(cb: (event: { diagnostics: unknown[] }) => void): void; open(request: unknown): Promise<unknown> } } }
      w.gridApi.lsp.onDiagnostics((event) => { if (event.diagnostics.length > 0 && w.__diagnosticsAt === undefined) w.__diagnosticsAt = Date.now() })
      return w.gridApi.lsp.open({ folder, path: 'src/bad.ts', version: 1, text })
    }, { folder: sandbox.projectFolder, text })
    await expect.poll(() => page.evaluate(() => (window as unknown as { __diagnosticsAt?: number }).__diagnosticsAt ?? 0), { timeout: 60_000 }).toBeGreaterThan(0)
    const firstDiagnostics = (await page.evaluate(() => (window as unknown as { __diagnosticsAt: number }).__diagnosticsAt)) - started
    const processes = await languageProcesses(app)
    expect(processes).toHaveLength(1)
    console.info(`typescript: first diagnostics ${firstDiagnostics} ms after open, language host ${Math.round(processes[0].memory / 1024)} MB`)
    expect(firstDiagnostics).toBeLessThan(15_000)
  } finally {
    await closeApp(app)
  }
})
