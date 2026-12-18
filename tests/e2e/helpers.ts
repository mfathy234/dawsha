import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { execFile, spawn } from 'node:child_process'
import { _electron as electron, expect, test, type ElectronApplication, type Locator, type Page } from '@playwright/test'

export async function closePaneViaActions(pane: Locator): Promise<void> {
  await pane.getByRole('button', { name: 'Pane actions' }).click()
  await pane.getByRole('menuitem', { name: 'Close pane' }).click()
}

export interface Sandbox {
  root: string
  userData: string
  projectFolder: string
  sessionsDir: string
  codexHome: string
  agyHome: string
  claudeHome: string
  openLog: string
  opsDir: string
  notifyLog: string
  quitLog: string
  pipe: string
}

export async function openTerminalPicker(pane: Locator): Promise<void> {
  await pane.getByRole('button', { name: 'Pane actions' }).click()
  await pane.getByRole('menuitem', { name: 'New terminal', exact: true }).click()
}

/** Opens a Shell tab from the pane menu and returns its terminal id once it, not the session before it, is the active one. */
export async function openShellTab(pane: Locator): Promise<string> {
  const before = await pane.locator('.term-host.active').first().getAttribute('data-term-id')
  await openTerminalPicker(pane)
  await pane.getByRole('menuitem', { name: 'Shell', exact: true }).click()
  const active = pane.locator('.term-host.active')
  await expect(active).toHaveCount(1)
  await expect(active).not.toHaveAttribute('data-term-id', before ?? '')
  return (await active.getAttribute('data-term-id'))!
}

export const APP_VERSION = JSON.parse(readFileSync(resolve(__dirname, '../../package.json'), 'utf8')).version as string

// Playwright disposes its server-side app object on exit; process() is unsafe after that.
interface AppProcess {
  proc: ReturnType<ElectronApplication['process']>
  mainPid: number | null
}
const appProcesses = new WeakMap<ElectronApplication, AppProcess>()

interface GridHook {
  bufferText(id: string): string
  rawBufferText(id: string): string
  lineText(id: string): string
  lastInput(id: string): string
  fontSize(id: string): number
  feed(id: string, data: string): void
  selectAll(id: string): void
}

/** Home as it was before the Board: every classic widget, saved by 1.16.5 so it stays. */
export const CLASSIC_HOME = {
  version: 2, openOnStart: true, density: 'comfortable',
  widgets: ['brief', 'summary', 'needs', 'sessions', 'todo', 'week', 'focus', 'projects', 'recap', 'prs', 'usage', 'resume', 'scheduled', 'actions', 'ports'].map(id => ({ id }))
}

export function createSandbox(options: { empty?: boolean; settings?: Record<string, unknown> } = {}): Sandbox {
  const root = mkdtempSync(join(tmpdir(), 'dawsha-e2e-'))
  const userData = join(root, 'userData')
  const projectFolder = join(root, 'Smoke Project')
  const sessionsDir = join(root, 'sessions')
  const codexHome = join(root, 'codex-home')
  const claudeHome = join(root, 'claude-home')
  const agyHome = join(root, 'agy-home')
  for (const dir of [userData, projectFolder, sessionsDir, codexHome, claudeHome, agyHome]) mkdirSync(dir, { recursive: true })
  const settings = {
    version: 2,
    lastSeenVersion: APP_VERSION,
    // A seeded profile is an existing user: no guided tour on launch, as no What's new dialog.
    tourSeen: true,
    // Pip is on by default; specs that are not about it start with it off and already introduced.
    companion: { enabled: false, introSeen: true, defaultedOn: true },
    // FILES_EDITOR=codemirror|monaco picks the Files editor for a whole run; a spec can still ask for one through `settings`.
    ...(process.env.FILES_EDITOR ? { filesEditor: process.env.FILES_EDITOR } : {}),
    ...options.settings,
    projects: [
      { id: 'smoke', name: 'Smoke', folder: projectFolder },
      { id: 'gone', name: 'Missing', folder: join(root, 'does-not-exist') }
    ]
  }
  if (!options.empty) writeFileSync(join(userData, 'settings.json'), JSON.stringify(settings), 'utf8')
  return {
    root,
    userData,
    projectFolder,
    sessionsDir,
    codexHome,
    agyHome,
    claudeHome,
    openLog: join(root, 'open.log'),
    opsDir: join(root, 'ops'),
    notifyLog: join(root, 'notify.log'),
    quitLog: join(root, 'quit.log'),
    pipe: process.platform === 'win32'
      ? String.raw`\\.\pipe\dawsha-e2e-${process.pid}-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`
      : join(tmpdir(), `dawsha-e2e-${process.pid}-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}.sock`)
  }
}

export async function launchApp(
  sandbox: Sandbox,
  extraEnv: Record<string, string> = {},
  chromiumArgs: string[] = [],
  entry = resolve(__dirname, '../../out/main/index.js')
): Promise<{ app: ElectronApplication; page: Page }> {
  if (!existsSync(entry)) throw new Error(`The app is not built: ${entry} is missing. Run npm run build first; Electron is not started without it.`)
  const env = { ...process.env } as Record<string, string>
  delete env.ELECTRON_RUN_AS_NODE
  const app = await electron.launch({
    // The window sits off-screen: without these, Windows occlusion tracking can report it hidden on a CI desktop,
    // and everything that rests while Dawsha is hidden (profiler, run bar, watchers, update checks) would rest in the test too.
    args: [entry, '--force-device-scale-factor=1', '--disable-features=CalculateNativeWinOcclusion', '--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding', ...chromiumArgs],
    env: {
      // Shared skills and agents stay inside the sandbox, so no run reads the ~/.agents of whoever runs the tests.
      DAWSHA_SHARED_HOME: join(sandbox.root, 'shared-home'),
      ...env,
      DAWSHA_USER_DATA: sandbox.userData,
      DAWSHA_APP_VERSION: APP_VERSION,
      DAWSHA_CLAUDE_COMMAND: 'cmd.exe',
      DAWSHA_CODEX_COMMAND: 'cmd.exe',
      DAWSHA_CODEX_HOME: sandbox.codexHome,
      DAWSHA_AGY_COMMAND: join(sandbox.root, 'no-agy.exe'),
      DAWSHA_AGY_HOME: sandbox.agyHome,
      DAWSHA_SHELL: 'cmd.exe',
      DAWSHA_SESSIONS_DIR: sandbox.sessionsDir,
      DAWSHA_CLAUDE_HOME: sandbox.claudeHome,
      DAWSHA_OPS_DIR: sandbox.opsDir,
      DAWSHA_OPEN_LOG: sandbox.openLog,
      DAWSHA_NOTIFY_LOG: sandbox.notifyLog,
      DAWSHA_QUIT_LOG: sandbox.quitLog,
      DAWSHA_PIPE: sandbox.pipe,
      // Off-screen window: test runs do not pop up on the desktop. Set DAWSHA_OFFSCREEN=0 to watch a run.
      DAWSHA_OFFSCREEN: process.env.DAWSHA_OFFSCREEN ?? '1',
      // Saved Claude accounts fetch their limits; a closed local port keeps every run off Anthropic's servers.
      DAWSHA_CLAUDE_API_BASE: 'http://127.0.0.1:9',
      // Specs expect to start on Sessions; Home's own spec turns this back on.
      DAWSHA_HOME_ON_START: '0',
      GCM_INTERACTIVE: 'never',
      GIT_AUTHOR_NAME: 'Test User',
      GIT_AUTHOR_EMAIL: 'test@example.invalid',
      GIT_COMMITTER_NAME: 'Test User',
      GIT_COMMITTER_EMAIL: 'test@example.invalid',
      ...extraEnv
    }
  })
  const proc = app.process()
  const tracked: AppProcess = { proc, mainPid: null }
  appProcesses.set(app, tracked)
  const output = recordOutput(app)
  if (typeof proc.stdout?.on === 'function') proc.stdout.on('data', (chunk: Buffer) => output('main', chunk.toString()))
  if (typeof proc.stderr?.on === 'function') proc.stderr.on('data', (chunk: Buffer) => output('main!', chunk.toString()))
  // Playwright waits for ChildProcess 'close', not 'exit'. Detached descendants can
  // inherit these pipes and prevent close forever, even after Electron has exited.
  const releasePipes = (): void => { for (const pipe of proc.stdio) pipe?.destroy() }
  proc.once('exit', releasePipes)
  if (proc.exitCode !== null || proc.signalCode !== null) releasePipes()
  try {
    tracked.mainPid = await app.evaluate(() => process.pid)
    const page = await app.firstWindow()
    if (typeof page.on === 'function') page.on('console', (message) => { if (message.type() === 'error' || message.type() === 'warning') output(`renderer ${message.type()}`, message.text()) })
    if (typeof page.on === 'function') page.on('pageerror', (error) => output('renderer error', error.stack ?? error.message))
    await page.waitForSelector('html[data-ready="true"]', { timeout: 30_000 })
    return { app, page }
  } catch (error) {
    await closeBounded(app)
    throw error
  }
}

export async function activeTermId(page: Page): Promise<string> {
  const id = await page.locator('.term-host.active').first().getAttribute('data-term-id')
  if (!id) throw new Error('No active terminal')
  return id
}

export const bufferText = (page: Page, id: string): Promise<string> =>
  page.evaluate((termId) => (window as unknown as { __grid: GridHook }).__grid.bufferText(termId), id)

/** The buffer with wrapped rows joined back into the lines the program printed, so a long prompt or path reads as one line. */
export const lineText = (page: Page, id: string): Promise<string> =>
  page.evaluate((termId) => (window as unknown as { __grid: GridHook }).__grid.lineText(termId), id)

/** The buffer as the program wrote it; bufferText puts Claude Code's visual-order Arabic back in reading order. */
export const rawBufferText = (page: Page, id: string): Promise<string> =>
  page.evaluate((termId) => (window as unknown as { __grid: GridHook }).__grid.rawBufferText(termId), id)

export const lastInput = (page: Page, id: string): Promise<string> =>
  page.evaluate((termId) => (window as unknown as { __grid: GridHook }).__grid.lastInput(termId), id)

export const feedTerminal = (page: Page, id: string, data: string): Promise<void> =>
  page.evaluate(([termId, text]) => (window as unknown as { __grid: GridHook }).__grid.feed(termId, text), [id, data])

export const selectAllText = (page: Page, id: string): Promise<void> =>
  page.evaluate((termId) => (window as unknown as { __grid: GridHook }).__grid.selectAll(termId), id)

export const fontSize = (page: Page, id: string): Promise<number> =>
  page.evaluate((termId) => (window as unknown as { __grid: GridHook }).__grid.fontSize(termId), id)

export const QUIT_BUDGET_MS = 10_000

async function killTree(proc: ReturnType<ElectronApplication['process']>, reason: string): Promise<void> {
  if (proc.exitCode !== null || proc.signalCode !== null || proc.pid === undefined) return
  console.warn(`[e2e] ${reason}: killing the app process tree (pid ${proc.pid})`)
  await new Promise<void>((resolve) => {
    execFile('taskkill', ['/pid', String(proc.pid), '/T', '/F'], { windowsHide: true, timeout: 1000 }, () => {
      // Tree enumeration itself can stall on Windows. The tracked launcher must
      // still exit so its inherited pipes and Playwright connection can close.
      if (proc.exitCode === null && proc.signalCode === null) proc.kill()
      resolve()
    })
  })
}

function reclaimLauncher(tracked: AppProcess): boolean {
  if (tracked.mainPid === null || tracked.mainPid === tracked.proc.pid) return false
  if (tracked.proc.exitCode !== null || tracked.proc.signalCode !== null) return false
  // On Windows Playwright launches through cmd.exe. Its close RPC can still be
  // waiting on that shell after the real Electron process is gone, even if the
  // browser context never emitted close. Only reclaim it while closing the app.
  try { process.kill(tracked.mainPid, 0); return false } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'ESRCH') return false
  }
  void killTree(tracked.proc, 'Electron exited but its launcher is still running')
  return true
}

async function waitForCleanup(work: Promise<unknown>, ms: number): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined
  try {
    await Promise.race([work, new Promise<void>((resolve) => { timer = setTimeout(resolve, ms) })])
  } finally {
    clearTimeout(timer)
  }
}

export async function closeApp(app: ElectronApplication): Promise<number> {
  await attachOutputOnFailure(app)
  const started = Date.now()
  const tracked = appProcesses.get(app)
  let proc = tracked?.proc
  try {
    proc ??= app.process()
  } catch {
    // The app has already exited. Still dispose its Playwright context below.
  }
  // Let Playwright close its debugger connection as it requests quit, before Electron exits.
  const reaper = tracked && process.platform === 'win32' ? setInterval(() => {
    if (reclaimLauncher(tracked)) clearInterval(reaper)
  }, 50) : undefined
  reaper?.unref()
  try {
    const closed = app.close().catch(() => undefined)
    await waitForCleanup(closed, QUIT_BUDGET_MS)
    const elapsed = Date.now() - started
    if (proc) await killTree(proc, 'quit took longer than the budget')
    await waitForCleanup(closed, 5_000)
    return elapsed
  } finally {
    clearInterval(reaper)
  }
}

export async function closeBounded(app: ElectronApplication): Promise<void> {
  await closeApp(app)
}

export interface CliResult {
  code: number | null
  out: string
  err: string
}

export function runCli(sandbox: Sandbox, args: string[], cwd: string = sandbox.root): Promise<CliResult> {
  const electronPath = require('electron') as unknown as string
  const env = { ...process.env, ELECTRON_RUN_AS_NODE: '1', DAWSHA_PIPE: sandbox.pipe } as Record<string, string>
  return new Promise((resolveResult, reject) => {
    const child = spawn(electronPath, [resolve(__dirname, '../../build/dawsha-cli.cjs'), ...args], { cwd, env })
    let out = ''
    let err = ''
    child.stdout.on('data', (chunk: Buffer) => (out += chunk.toString()))
    child.stderr.on('data', (chunk: Buffer) => (err += chunk.toString()))
    child.on('error', reject)
    child.on('close', (code) => resolveResult({ code, out: out.trim(), err: err.trim() }))
  })
}

export type SettingsSectionId = 'general' | 'appearance' | 'notifications' | 'agents' | 'accounts' | 'mcp' | 'features' | 'import' | 'updates' | 'highlights' | 'changelog' | 'about' | 'remote'

export async function openSettings(page: Page, section: SettingsSectionId = 'general'): Promise<void> {
  const button = page.locator('#settings-button')
  const tab = section === 'highlights' ? 'notifications' : section === 'changelog' ? 'about' : section
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click()
  await expect(page.locator('.settings-view')).toBeVisible()
  await page.locator(`#settings-tab-${tab}`).click()
  await expect(page.locator(`#settings-tab-${tab}`)).toHaveAttribute('aria-selected', 'true')
}

export async function closeSettings(page: Page): Promise<void> {
  const button = page.locator('#settings-button')
  if ((await button.getAttribute('aria-pressed')) === 'true') await button.click()
  await expect(page.locator('.settings-view')).toBeHidden()
}

export type MoreMenuView = 'projects' | 'usage' | 'work' | 'agents' | 'skills' | 'layouts'

/** Opens a view that lives under the top bar's More menu (Projects, Usage, Work, Agent tools, Skills, Layouts). */
export async function openMore(page: Page, view: MoreMenuView): Promise<void> {
  if (view === 'skills' || view === 'work') {
    const button = page.locator(`#${view}-button`)
    if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click()
    return
  }
  await page.locator('#more-button').click()
  await page.locator(`#${view}-menu-item`).click()
}

/** A project without open sessions starts as a one-line row; this opens it the way a click does, so its closed sessions show. */
export async function openQuietProject(page: Page, name = 'Smoke'): Promise<void> {
  const toggle = page.locator('.proj-row.quiet-row', { hasText: name }).locator('.quiet-toggle')
  if ((await toggle.count()) > 0) await toggle.click()
}

/** Every Side panel tab, its label and the Review button sit fully inside the panel, with no clipped text and no sideways scroll. */
export async function expectSidePanelFits(page: Page): Promise<void> {
  const panel = page.locator('.side-panel')
  const strip = page.locator('.side-panel-tabs')
  const panelBox = (await panel.boundingBox())!
  const stripBox = (await strip.boundingBox())!
  const inside = (box: { x: number; width: number }, outer: { x: number; width: number }): boolean => box.x >= outer.x - 0.5 && box.x + box.width <= outer.x + outer.width + 0.5
  expect(await strip.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
  const tabs = page.locator('.side-panel-tab')
  expect(await tabs.count()).toBe(6)
  for (let index = 0; index < 6; index += 1) {
    const tab = tabs.nth(index)
    const tabBox = (await tab.boundingBox())!
    expect(inside(tabBox, stripBox)).toBe(true)
    expect(inside(tabBox, panelBox)).toBe(true)
    const label = tab.locator('.side-panel-tab-label')
    expect(inside((await label.boundingBox())!, tabBox)).toBe(true)
    expect(await label.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
    const count = tab.locator('.side-panel-count')
    if ((await count.count()) > 0) expect(inside((await count.boundingBox())!, panelBox)).toBe(true)
  }
  await expect(page.locator('#side-panel-review')).toHaveCount(0)
  expect(inside((await page.locator('.side-panel-close').boundingBox())!, panelBox)).toBe(true)
}

const SERVICES_TABS = new Set(['Performance', 'Databases'])

/** Opens a Services page: Performance, Databases and SQL have tabs; the others sit in the More menu. */
export async function openServicesPage(page: Page, name: string): Promise<void> {
  const tabs = page.locator('.services-view .svc-tabs')
  if (SERVICES_TABS.has(name)) { await tabs.getByRole('button', { name, exact: true }).click(); return }
  await tabs.locator('.svc-more').click()
  await page.getByRole('menuitemradio', { name, exact: true }).click()
}

// What the app printed, kept per launch and attached to a failed test, so a failure on CI shows the app's own errors.
const appOutput = new WeakMap<ElectronApplication, string[]>()
const OUTPUT_LINES = 3000

function recordOutput(app: ElectronApplication): (source: string, text: string) => void {
  const lines: string[] = []
  appOutput.set(app, lines)
  return (source, text) => {
    for (const line of text.split(/\r?\n/)) if (line.trim() !== '') lines.push(`${new Date().toISOString().slice(11, 23)} [${source}] ${line}`)
    if (lines.length > OUTPUT_LINES) lines.splice(0, lines.length - OUTPUT_LINES)
  }
}

async function attachOutputOnFailure(app: ElectronApplication): Promise<void> {
  const lines = appOutput.get(app)
  if (!lines) return
  let info: ReturnType<typeof test.info>
  try { info = test.info() } catch { return }
  // A failing expect has not reached info.errors yet when closeApp runs in a finally, so always attach: the trace keeps it only for a failure.
  if (lines.length > 0) await info.attach('app-output.txt', { body: lines.join('\n'), contentType: 'text/plain' }).catch(() => undefined)
  // What each window showed at the end: an Electron trace has no DOM snapshots, so this is the only record of the screen.
  let windows: Page[] = []
  try { windows = app.windows() } catch { return }
  const shots = await Promise.all(windows.map(async (page, index) => {
    const tree = await page.locator('body').ariaSnapshot({ timeout: 2_000 }).catch((error: Error) => `(no snapshot: ${error.message})`)
    const visibility = await page.evaluate(() => `${document.visibilityState}, focus ${document.hasFocus()}`).catch(() => 'unknown')
    return `## window ${index + 1}: ${page.url()} (${visibility})\n${tree}`
  }))
  if (shots.length > 0) await info.attach('screen.txt', { body: shots.join('\n\n'), contentType: 'text/plain' }).catch(() => undefined)
}
