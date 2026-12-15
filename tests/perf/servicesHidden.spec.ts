import { execFile } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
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

test('Services spawns no child process and never blocks main while its views are hidden', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    const mainPid = await app.evaluate(() => process.pid)
    await page.locator('#services-button').click()
    await page.locator('.services-view .svc-tabs').getByRole('button', { name: 'Performance', exact: true }).click()
    await page.waitForTimeout(5000)
    if (process.platform === 'win32') expect((await children(mainPid)).some((c) => /powershell|pwsh/i.test(c.name))).toBe(true)

    // Leave Services (the rail button toggles back to the grid): the lease and the view's own timers must stop everything that sampled.
    await page.locator('#services-button').click()
    await expect(page.locator('.services-view')).toBeHidden()
    await page.waitForTimeout(9000)

    const baseline = new Set((await children(mainPid)).map((c) => c.pid))
    const spawned: string[] = []
    for (let second = 0; second < 12; second++) {
      for (const child of await children(mainPid)) if (!baseline.has(child.pid) && /powershell|pwsh|^ps$|docker|node\.exe|cmd/i.test(child.name)) spawned.push(`${child.pid} ${child.name}`)
      await page.waitForTimeout(1000)
    }
    expect(spawned).toEqual([])
    const sampler = (await children(mainPid)).filter((c) => /powershell|pwsh/i.test(c.name))
    expect(sampler.map((c) => c.name)).toEqual([])

    const slow = join(await app.evaluate(({ app: electron }) => electron.getPath('logs')), 'dawsha-slow.log')
    const lines = existsSync(slow) ? readFileSync(slow, 'utf8').split('\n').filter((line) => line.includes('main blocked')) : []
    expect(lines).toEqual([])
  } finally { await closeApp(app) }
})
