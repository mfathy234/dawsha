import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

const FLAT_FILES = 2500
const STORM_FILES = 200

const git = (cwd: string, ...args: string[]): void => {
  execFileSync('git', ['-c', 'core.autocrlf=false', '-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid', ...args], { cwd, encoding: 'utf8' })
}

async function observeLongTasks(page: Page): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __long?: number[] }
    if (w.__long) return
    w.__long = []
    new PerformanceObserver((list) => { for (const entry of list.getEntries()) w.__long!.push(entry.duration) }).observe({ type: 'longtask', buffered: false })
  })
}

const takeLongTasks = (page: Page): Promise<number[]> => page.evaluate(() => (window as unknown as { __long: number[] }).__long.splice(0))

async function countIpc(app: ElectronApplication): Promise<void> {
  await app.evaluate(({ ipcMain }) => {
    const g = globalThis as unknown as { __ipc?: Record<string, number> }
    if (g.__ipc) return
    const counts: Record<string, number> = {}
    g.__ipc = counts
    const handlers = (ipcMain as unknown as { _invokeHandlers?: Map<string, (...args: unknown[]) => unknown> })._invokeHandlers
    if (!handlers) return
    for (const [channel, handler] of [...handlers.entries()]) {
      handlers.set(channel, (...args: unknown[]) => {
        counts[channel] = (counts[channel] ?? 0) + 1
        return handler(...args)
      })
    }
  })
}

const takeIpc = (app: ElectronApplication): Promise<Record<string, number>> => app.evaluate(() => {
  const g = globalThis as unknown as { __ipc: Record<string, number> }
  const copy = { ...g.__ipc }
  for (const key of Object.keys(g.__ipc)) delete g.__ipc[key]
  return copy
})

test('the tree draws a window of rows, and a 200 file watcher storm patches it without a listing or a long task', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  const repo = sandbox.projectFolder
  git(repo, 'init', '-q', '-b', 'main')
  mkdirSync(join(repo, 'flat'), { recursive: true })
  for (let i = 0; i < FLAT_FILES; i++) writeFileSync(join(repo, 'flat', `file${String(i).padStart(4, '0')}.ts`), `export const v${i} = ${i}\n`)
  git(repo, 'add', '.')
  git(repo, 'commit', '-q', '-m', 'seed')
  const { app, page } = await launchApp(sandbox)
  try {
    await observeLongTasks(page)
    const started = Date.now()
    await page.locator('#files-button').click()
    await expect(page.locator('.files-row[data-path="flat"]')).toBeVisible({ timeout: 30_000 })
    const openMs = Date.now() - started
    await page.locator('.files-row[data-path="flat"]').click()
    await expect(page.locator('.files-row[data-path="flat/file0000.ts"]')).toBeVisible()
    const drawn = await page.locator('.files-row').count()
    expect(drawn).toBeLessThan(80)
    await expect(page.locator('.files-tree-inner')).toHaveCSS('height', `${(FLAT_FILES + 1) * 28}px`)

    await page.locator('#files-tree').focus()
    await takeLongTasks(page)
    for (let i = 0; i < 100; i++) await page.keyboard.press('ArrowDown')
    const arrows = await takeLongTasks(page)
    expect(Math.max(0, ...arrows)).toBeLessThan(200)
    expect(await page.locator('.files-row').count()).toBeLessThan(80)

    await page.waitForTimeout(1500)
    await takeLongTasks(page)
    await countIpc(app)
    for (let i = 0; i < STORM_FILES; i++) {
      writeFileSync(join(repo, 'flat', `storm${String(i).padStart(3, '0')}.ts`), `export const s${i} = ${i}\n`)
      if (i % 20 === 19) await page.waitForTimeout(100)
    }
    await page.waitForTimeout(4000)
    const storm = await takeLongTasks(page)
    const ipc = await takeIpc(app)
    console.log(JSON.stringify({ openMs, drawn, arrowMaxMs: Math.round(Math.max(0, ...arrows)), stormLongTasks: storm.length, stormMaxMs: Math.round(Math.max(0, ...storm)), explorerList: ipc['explorer:list'] ?? 0, explorerProbe: ipc['explorer:probe'] ?? 0, gitStatus: ipc['git:status'] ?? 0 }))
    expect(Math.max(0, ...storm)).toBeLessThan(500)
    expect(ipc['explorer:list'] ?? 0).toBe(0)
    expect(ipc['explorer:probe'] ?? 0).toBeGreaterThan(0)
    expect(ipc['git:status'] ?? 0).toBeLessThan(6)
  } finally { await closeApp(app) }
})
