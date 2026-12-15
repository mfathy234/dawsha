import { execFile } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

const exec = promisify(execFile)

async function children(pid: number): Promise<{ pid: number; name: string }[]> {
  if (process.platform === 'win32') {
    const { stdout } = await exec('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command',
      `@(Get-CimInstance Win32_Process -Filter "ParentProcessId=${pid}" | ForEach-Object { "$($_.ProcessId) $($_.Name)" }) -join "\`n"`], { windowsHide: true })
    return stdout.split(/\r?\n/).filter(Boolean).map((line) => ({ pid: Number(line.split(' ')[0]), name: line.split(' ').slice(1).join(' ') }))
  }
  const { stdout } = await exec('ps', ['-o', 'pid=,comm=', '--ppid', String(pid)])
  return stdout.split('\n').filter(Boolean).map((line) => ({ pid: Number(line.trim().split(/\s+/)[0]), name: line.trim().split(/\s+/).slice(1).join(' ') }))
}

test('the Tests view starts no process and does not block main while it is hidden, shown or left again', async () => {
  const sandbox = createSandbox()
  const stub = join(sandbox.root, 'test-stub')
  cpSync(join(__dirname, '../unit/fixtures/testing'), stub, { recursive: true })
  mkdirSync(join(sandbox.projectFolder, 'tests'), { recursive: true })
  writeFileSync(join(sandbox.projectFolder, 'package.json'), JSON.stringify({ devDependencies: { vitest: '3.0.0' } }))
  writeFileSync(join(sandbox.projectFolder, 'a.test.ts'), "test('a', () => {})\n")
  const { app, page } = await launchApp(sandbox, { DAWSHA_TEST_STUB: stub })
  try {
    const mainPid = await app.evaluate(() => process.pid)
    await page.locator('#files-button').click()
    await page.waitForTimeout(1500)
    const baseline = new Set((await children(mainPid)).map((c) => c.pid))
    if (await page.locator('#files-mode-tests').isVisible()) await page.locator('#files-mode-tests').click()
    else {
      await page.locator('#files-modes-more').click()
      await page.getByRole('menuitem', { name: 'Tests' }).click()
    }
    await expect(page.locator('#files-tests')).toBeVisible()
    await page.waitForTimeout(1500)
    await page.locator('#files-mode-files').click()
    const spawned: string[] = []
    for (let second = 0; second < 10; second++) {
      for (const child of await children(mainPid)) if (!baseline.has(child.pid) && /powershell|pwsh|^ps$|node|dotnet|python|cmd/i.test(child.name)) spawned.push(`${child.pid} ${child.name}`)
      await page.waitForTimeout(1000)
    }
    expect(spawned).toEqual([])
    expect(existsSync(join(stub, 'runs.log'))).toBe(false)
    const slow = join(await app.evaluate(({ app: electron }) => electron.getPath('logs')), 'dawsha-slow.log')
    const lines = existsSync(slow) ? readFileSync(slow, 'utf8').split('\n').filter((line) => line.includes('main blocked')) : []
    expect(lines).toEqual([])
  } finally { await closeApp(app) }
})
