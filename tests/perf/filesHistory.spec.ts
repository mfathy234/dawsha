import { execFile } from 'node:child_process'
import { existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs'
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

test('History spawns nothing and writes nothing while its tab is not open, and a save writes one debounced file', async () => {
  const sandbox = createSandbox()
  mkdirSync(join(sandbox.projectFolder, 'src'), { recursive: true })
  writeFileSync(join(sandbox.projectFolder, 'src', 'a.ts'), 'export const one = 1\n')
  const { app, page } = await launchApp(sandbox)
  try {
    const mainPid = await app.evaluate(() => process.pid)
    await page.locator('#files-button').click()
    await page.locator('.files-row[data-path="src"]').click()
    await page.locator('.files-row[data-path="src/a.ts"]').click()
    await page.waitForTimeout(6000)
    const historyDir = join(sandbox.userData, 'local-history')
    expect(existsSync(historyDir)).toBe(false)

    const baseline = new Set((await children(mainPid)).map((c) => c.pid))
    const spawned: string[] = []
    for (let second = 0; second < 8; second++) {
      for (const child of await children(mainPid)) if (!baseline.has(child.pid) && /git|powershell|pwsh|node|cmd/i.test(child.name)) spawned.push(`${child.pid} ${child.name}`)
      await page.waitForTimeout(1000)
    }
    expect(spawned).toEqual([])
    expect(existsSync(historyDir)).toBe(false)

    await page.locator('.files-editor:not([hidden]) .cm-content').click()
    await page.keyboard.press('e')
    await page.keyboard.press('Control+End')
    for (let n = 0; n < 5; n++) {
      await page.keyboard.type(`// ${n}`)
      await page.keyboard.press('Control+s')
    }
    await page.waitForTimeout(4500)
    const projects = readdirSync(historyDir)
    expect(projects.length).toBe(1)
    expect(readdirSync(join(historyDir, projects[0])).filter((name) => name.endsWith('.json')).length).toBe(1)
    expect(readdirSync(join(historyDir, projects[0])).filter((name) => name.endsWith('.tmp')).length).toBe(0)
  } finally { await closeApp(app) }
})
