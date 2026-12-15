import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type CDPSession, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from '../e2e/helpers'
import { editorOf } from '../e2e/support/editorPage'

const OUT = join('test-results', 'perf')
const DIRS = 100
const FILES_PER_DIR = 20
const BIG_LINES = 4000
const STORM_FILES = 200
const HIDDEN_WATCH_MS = 8000

interface LongTasks {
  count: number
  maxMs: number
  totalMs: number
}

const git = (cwd: string, ...args: string[]): void => {
  execFileSync('git', ['-c', 'core.autocrlf=false', '-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid', ...args], { cwd, encoding: 'utf8' })
}

/** About 2,000 small files in 100 folders and one 4,000-line TypeScript file, committed on main: a mid-size project. */
function makeMidSizeProject(sandbox: Sandbox): string {
  const repo = sandbox.projectFolder
  git(repo, 'init', '-q', '-b', 'main')
  for (let d = 0; d < DIRS; d++) {
    const dir = join(repo, 'src', `module${String(d).padStart(3, '0')}`)
    mkdirSync(dir, { recursive: true })
    for (let f = 0; f < FILES_PER_DIR; f++) writeFileSync(join(dir, `file${f}.ts`), `export const value${d}_${f} = ${f}\nexport function run${d}_${f}() {\n  return value${d}_${f}\n}\n`)
  }
  mkdirSync(join(repo, 'big'), { recursive: true })
  const lines: string[] = ['// PERF_BIG_FILE']
  for (let i = 0; i < BIG_LINES; i++) lines.push(`export function fn${i}(a: number, b: number): number { return a * ${i} + b }`)
  writeFileSync(join(repo, 'big', 'Large.ts'), lines.join('\n') + '\n')
  git(repo, 'add', '.')
  git(repo, 'commit', '-q', '-m', 'seed')
  return repo
}

async function observeLongTasks(page: Page): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __long?: number[] }
    if (w.__long) return
    w.__long = []
    new PerformanceObserver((list) => { for (const entry of list.getEntries()) w.__long!.push(entry.duration) }).observe({ type: 'longtask', buffered: false })
  })
}

async function takeLongTasks(page: Page): Promise<LongTasks> {
  const durations = await page.evaluate(() => {
    const w = window as unknown as { __long: number[] }
    const taken = w.__long.splice(0)
    return taken
  })
  return { count: durations.length, maxMs: Math.round(Math.max(0, ...durations)), totalMs: Math.round(durations.reduce((sum, value) => sum + value, 0)) }
}

/** From a key going down to the frame after it was handled: the delay a typist feels. */
async function observeKeyLatency(page: Page): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __keys?: number[] }
    if (w.__keys) return
    w.__keys = []
    window.addEventListener('keydown', () => {
      const started = performance.now()
      requestAnimationFrame(() => w.__keys!.push(performance.now() - started))
    }, true)
  })
}

async function takeKeyLatency(page: Page): Promise<{ keys: number; p95Ms: number; maxMs: number }> {
  const values = await page.evaluate(() => (window as unknown as { __keys: number[] }).__keys.splice(0))
  const sorted = [...values].sort((a, b) => a - b)
  return { keys: sorted.length, p95Ms: Math.round(sorted[Math.floor(sorted.length * 0.95)] ?? 0), maxMs: Math.round(sorted[sorted.length - 1] ?? 0) }
}

async function settle(page: Page, ms = 600): Promise<void> {
  await page.waitForTimeout(ms)
  await takeLongTasks(page)
}

async function openFiles(page: Page): Promise<number> {
  const started = Date.now()
  await page.locator('#files-button').click()
  await expect(page.locator('.files-row[data-path="src"]')).toBeVisible({ timeout: 30_000 })
  return Date.now() - started
}

async function openFile(page: Page, path: string, marker: string): Promise<number> {
  const started = Date.now()
  await page.locator('.files-row[data-path="big"]').click()
  await page.locator(`.files-row[data-path="${path}"]`).click()
  await expect(editorOf(page).content).toContainText(marker, { timeout: 30_000 })
  return Date.now() - started
}

async function mainBlockedLines(app: ElectronApplication): Promise<string[]> {
  const slow = join(await app.evaluate(({ app: electron }) => electron.getPath('logs')), 'dawsha-slow.log')
  return existsSync(slow) ? readFileSync(slow, 'utf8').split('\n').filter((line) => line.includes('main blocked')) : []
}

/** Counts every ipcMain invoke handler call and every ipcRenderer.send message from now on, by channel. */
async function countIpc(app: ElectronApplication): Promise<void> {
  await app.evaluate(({ ipcMain }) => {
    const g = globalThis as unknown as { __ipc?: Record<string, number> }
    if (g.__ipc) return
    const counts: Record<string, number> = {}
    g.__ipc = counts
    const handlers = (ipcMain as unknown as { _invokeHandlers?: Map<string, (...args: unknown[]) => unknown> })._invokeHandlers
    if (handlers) {
      for (const [channel, handler] of [...handlers.entries()]) {
        handlers.set(channel, (...args: unknown[]) => {
          counts[channel] = (counts[channel] ?? 0) + 1
          return handler(...args)
        })
      }
    }
    const emit = ipcMain.emit.bind(ipcMain)
    ipcMain.emit = ((channel: string, ...args: unknown[]) => {
      counts[`send:${channel}`] = (counts[`send:${channel}`] ?? 0) + 1
      return emit(channel, ...args)
    }) as typeof ipcMain.emit
  })
}

async function takeIpc(app: ElectronApplication): Promise<Record<string, number>> {
  return app.evaluate(() => {
    const g = globalThis as unknown as { __ipc: Record<string, number> }
    const copy = { ...g.__ipc }
    for (const key of Object.keys(g.__ipc)) delete g.__ipc[key]
    return copy
  })
}

/** Remembers which timer callbacks fire. Callbacks are told apart by their source text, so a timer only Files starts shows up as a new key. */
async function countTimers(page: Page): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __timers?: Record<string, number>; __wrapped?: boolean }
    if (w.__wrapped) return
    w.__wrapped = true
    w.__timers = {}
    const keyOf = (fn: unknown): string => String(fn).replace(/\s+/g, ' ').slice(0, 120)
    const wrap = (name: 'setTimeout' | 'setInterval'): void => {
      const original = window[name].bind(window) as (handler: TimerHandler, timeout?: number, ...args: unknown[]) => number
      ;(window as unknown as Record<string, unknown>)[name] = (handler: TimerHandler, timeout?: number, ...args: unknown[]): number => {
        if (typeof handler !== 'function') return original(handler, timeout, ...args)
        const key = `${name}:${keyOf(handler)}`
        return original((...inner: unknown[]) => {
          w.__timers![key] = (w.__timers![key] ?? 0) + 1
          return (handler as (...a: unknown[]) => unknown)(...inner)
        }, timeout, ...args)
      }
    }
    wrap('setTimeout')
    wrap('setInterval')
  })
}

async function takeTimers(page: Page): Promise<Record<string, number>> {
  return page.evaluate(() => {
    const w = window as unknown as { __timers: Record<string, number> }
    const copy = { ...w.__timers }
    for (const key of Object.keys(w.__timers)) delete w.__timers[key]
    return copy
  })
}

const sessions = new WeakMap<Page, CDPSession | null>()

/** Total script time in the renderer so far. The counters start when the session is first opened, so open it early and compare two readings. */
async function rendererScriptMs(page: Page): Promise<number | null> {
  try {
    let session = sessions.get(page)
    if (session === undefined) {
      session = await page.context().newCDPSession(page)
      await session.send('Performance.enable')
      sessions.set(page, session)
    }
    if (session === null) return null
    const { metrics } = await session.send('Performance.getMetrics')
    const script = metrics.find((metric) => metric.name === 'ScriptDuration')
    return script ? Math.round(script.value * 1000) : null
  } catch {
    sessions.set(page, null)
    return null
  }
}

/** Proves the long-task observer sees a task, so a count of zero means something. */
async function calibrate(page: Page): Promise<void> {
  await page.evaluate(() => {
    window.setTimeout(() => {
      const until = performance.now() + 120
      while (performance.now() < until) { /* busy */ }
    }, 0)
  })
  await page.waitForTimeout(400)
  expect((await takeLongTasks(page)).count).toBeGreaterThan(0)
}

function record(name: string, values: Record<string, unknown>): void {
  mkdirSync(OUT, { recursive: true })
  const file = join(OUT, 'files-baseline.json')
  const known = existsSync(file) ? (JSON.parse(readFileSync(file, 'utf8')) as Record<string, unknown>) : {}
  known[name] = values
  writeFileSync(file, JSON.stringify(known, null, 2))
  console.log(`[files-perf] ${name} ${JSON.stringify(values)}`)
}

test('Files opens, opens a file, and keeps caret moves and keystrokes short', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  makeMidSizeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await observeLongTasks(page)
    await calibrate(page)
    await observeKeyLatency(page)
    await rendererScriptMs(page)
    const openFilesMs = await openFiles(page)
    await settle(page, 1500)
    const openFileMs = await openFile(page, 'big/Large.ts', 'PERF_BIG_FILE')
    await settle(page, 1000)

    const editor = editorOf(page)
    await editor.content.click()
    for (let i = 0; i < 150; i++) await page.keyboard.press('ArrowDown')
    const caret = await takeLongTasks(page)
    const caretKeys = await takeKeyLatency(page)

    await takeLongTasks(page)
    await takeKeyLatency(page)
    await page.keyboard.type('const typed = 1\n'.repeat(12), { delay: 0 })
    const typing = await takeLongTasks(page)
    const typingKeys = await takeKeyLatency(page)

    record('open and input', { project: `${DIRS * FILES_PER_DIR} files + ${BIG_LINES} line file`, openFilesMs, openFileMs, caretMove150: caret, caretKeyToFrame: caretKeys, keystrokes192: typing, keystrokeToFrame: typingKeys })
    expect(openFilesMs).toBeLessThan(10_000)
    expect(openFileMs).toBeLessThan(10_000)
    expect(caret.maxMs).toBeLessThan(1000)
    expect(typing.maxMs).toBeLessThan(1000)
  } finally { await closeApp(app) }
})

test('a watcher storm from an agent writing 200 files does not freeze Files or main', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  const repo = makeMidSizeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await observeLongTasks(page)
    await rendererScriptMs(page)
    await openFiles(page)
    await openFile(page, 'big/Large.ts', 'PERF_BIG_FILE')
    await settle(page, 2000)
    await countIpc(app)
    const scriptBefore = await rendererScriptMs(page)
    const blockedBefore = (await mainBlockedLines(app)).length

    const started = Date.now()
    for (let i = 0; i < STORM_FILES; i++) {
      const dir = join(repo, 'agent', `batch${i % 10}`)
      mkdirSync(dir, { recursive: true })
      writeFileSync(join(dir, `out${i}.ts`), `export const generated${i} = ${i}\n`.repeat(20))
      if (i % 10 === 9) await page.waitForTimeout(150)
    }
    const writeMs = Date.now() - started
    await expect(page.locator('.files-row[data-path="agent"]')).toBeVisible({ timeout: 30_000 })
    await page.waitForTimeout(4000)
    const longTasks = await takeLongTasks(page)
    const ipc = await takeIpc(app)
    const scriptAfter = await rendererScriptMs(page)
    const blocked = (await mainBlockedLines(app)).length - blockedBefore
    const treeRefreshes = (ipc['project:files'] ?? 0)
    const gitStatuses = (ipc['git:status'] ?? 0)

    record('watcher storm', {
      files: STORM_FILES, writeMs, longTasks, rendererScriptMs: scriptBefore !== null && scriptAfter !== null ? scriptAfter - scriptBefore : null,
      treeListings: treeRefreshes, gitStatusCalls: gitStatuses, mainBlockedLines: blocked, ipcByChannel: ipc
    })
    expect(longTasks.maxMs).toBeLessThan(2000)
    expect(blocked).toBe(0)
  } finally { await closeApp(app) }
})

test('hidden Files starts no timer, makes no files IPC call and never blocks main', async () => {
  test.setTimeout(240_000)
  const watch = async (openFilesFirst: boolean): Promise<{ timers: Record<string, number>; ipc: Record<string, number>; blocked: string[]; scriptMs: number | null }> => {
    const sandbox = createSandbox()
    makeMidSizeProject(sandbox)
    const { app, page } = await launchApp(sandbox)
    try {
      await countTimers(page)
      await rendererScriptMs(page)
      if (openFilesFirst) {
        await openFiles(page)
        await openFile(page, 'big/Large.ts', 'PERF_BIG_FILE')
        await page.waitForTimeout(1500)
        await page.locator('#files-button').click()
        await expect(page.locator('#files-view')).toBeHidden()
      }
      await page.waitForTimeout(3000)
      await countIpc(app)
      await takeTimers(page)
      const before = await rendererScriptMs(page)
      await page.waitForTimeout(HIDDEN_WATCH_MS)
      const after = await rendererScriptMs(page)
      return { timers: await takeTimers(page), ipc: await takeIpc(app), blocked: await mainBlockedLines(app), scriptMs: before !== null && after !== null ? after - before : null }
    } finally { await closeApp(app) }
  }

  const control = await watch(false)
  const afterFiles = await watch(true)
  const onlyAfterFiles = Object.keys(afterFiles.timers).filter((key) => !(key in control.timers))
  const filesChannels = Object.keys(afterFiles.ipc).filter((channel) => /^(send:)?(files:|project:|code-nav:|git:status|git:files|git:untracked)/.test(channel))
  record('hidden Files', {
    watchedMs: HIDDEN_WATCH_MS, controlTimerFires: Object.values(control.timers).reduce((sum, count) => sum + count, 0), afterFilesTimerFires: Object.values(afterFiles.timers).reduce((sum, count) => sum + count, 0),
    timersOnlyAfterFiles: onlyAfterFiles, filesIpcCalls: filesChannels.map((channel) => `${channel}:${afterFiles.ipc[channel]}`), controlScriptMs: control.scriptMs, afterFilesScriptMs: afterFiles.scriptMs, mainBlockedLines: afterFiles.blocked.length
  })
  expect(onlyAfterFiles).toEqual([])
  expect(filesChannels).toEqual([])
  expect(afterFiles.blocked).toEqual([])
})

test('the code editor library loads on the first file only, and a second file opens fast', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  makeMidSizeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    const loaded = (): Promise<string[]> => page.evaluate(() => performance.getEntriesByType('resource').map((entry) => entry.name).filter((name) => /assets\/(runtime|editorWorker)-/.test(name)))
    expect(await loaded()).toEqual([])
    await openFiles(page)
    await settle(page, 1000)
    expect(await loaded()).toEqual([])
    await observeLongTasks(page)
    const firstMs = await openFile(page, 'big/Large.ts', 'PERF_BIG_FILE')
    const library = await loaded()
    const firstTasks = await takeLongTasks(page)
    await settle(page, 500)
    const started = Date.now()
    await page.locator('.files-row[data-path="src"]').click()
    await page.locator('.files-row[data-path="src/module000"]').click()
    await page.locator('.files-row[data-path="src/module000/file1.ts"]').click({ modifiers: ['Control'] })
    await expect(editorOf(page).content).toContainText('value0_1')
    const secondMs = Date.now() - started
    record('editor library', { firstFileMs: firstMs, secondFileMs: secondMs, libraryFiles: library.length, longTasksOnFirstFile: firstTasks })
    expect(library.length).toBeGreaterThan(0)
    expect(secondMs).toBeLessThan(3000)
  } finally { await closeApp(app) }
})
