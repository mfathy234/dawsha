import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'
import { seedLoad } from './loadHarness'
import { parseCimJson, treeTotal } from './baseline/processTree'
import { renderMarkdown, type Baseline, type ScenarioResult } from './baseline/report'
import { sampleEvery } from './baseline/sampler'
import { summarize } from './baseline/stats'

// Electron baseline for the native port (docs/plans/2026-12-15-native-rust-port.md, milestone 0).
// npm run build && npx playwright test -c playwright.perf.config.ts baseline
const ECHO_CAP_MS = 10_000
const STREAM = resolve(__dirname, '../support/streamAgent.cjs')
const OUT = process.env.PERF_OUT ?? resolve(__dirname, 'out')
const SECONDS = Number(process.env.BASELINE_SECONDS ?? 60)
const KEYS = 20
const pkg = require('../../package.json') as { version: string }

interface Scenario { name: string; panes: number; kbps: string; hidden: boolean; typing: boolean }
const SCENARIOS: Scenario[] = [
  { name: 'idle-one-pane', panes: 1, kbps: '0', hidden: false, typing: false },
  { name: 'nine-streaming-panes', panes: 9, kbps: '30', hidden: false, typing: true },
  { name: 'hidden-window', panes: 9, kbps: '30', hidden: true, typing: false }
]
const results: ScenarioResult[] = []

function processRows(): ReturnType<typeof parseCimJson> {
  const text = execFileSync('powershell.exe', ['-NoProfile', '-Command',
    'Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,PrivatePageCount | ConvertTo-Json -Compress'],
  { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
  return parseCimJson(text)
}

async function typeAndTime(page: Page): Promise<number[]> {
  const host = page.locator('.pane:not([hidden]) .term-host.active').first()
  await host.click()
  const id = (await host.getAttribute('data-term-id')) ?? ''
  const times: number[] = []
  // The stream agent answers every input chunk with @@KEY<n>@@, so an echo is the counter going up.
  const lastEcho = () => page.evaluate((term) => {
    const text = (window as unknown as { __grid: { viewportText(id: string, n: number): string } }).__grid.viewportText(term, 80)
    return Math.max(0, ...[...text.matchAll(/@@KEY(\d+)@@/g)].map((m) => Number(m[1])))
  }, id)
  for (let i = 1; i <= KEYS; i += 1) {
    const before = await lastEcho()
    const started = Date.now()
    await page.keyboard.press('x')
    // A slow echo is a measurement, not a failure: wait up to ECHO_CAP_MS and record what it took.
    while ((await lastEcho()) <= before && Date.now() - started < ECHO_CAP_MS) await page.waitForTimeout(5)
    times.push(Date.now() - started)
    await page.waitForTimeout(Math.floor((SECONDS * 1000) / KEYS / 2))
  }
  return times
}

for (const scenario of SCENARIOS) {
  test(`baseline: ${scenario.name}`, async () => {
    const sandbox = createSandbox()
    seedLoad(sandbox, { chat: false, chatView: false, panes: scenario.panes })
    const { app, page } = await launchApp(sandbox, {
      DAWSHA_CLAUDE_COMMAND: process.execPath,
      DAWSHA_CLAUDE_ARGS: JSON.stringify([STREAM, 'claude']),
      STREAM_KBPS: scenario.kbps,
      DAWSHA_OFFSCREEN: '0'
    })
    try {
      await app.evaluate(({ BrowserWindow }, hidden) => { const w = BrowserWindow.getAllWindows()[0]; w.setContentSize(1600, 950); if (hidden) w.hide(); else w.showInactive() }, scenario.hidden)
      await expect(page.locator('.term-host')).toHaveCount(scenario.panes, { timeout: 60_000 })
      await page.waitForTimeout(15_000)
      const pid = await app.evaluate(() => process.pid)
      const memory = sampleEvery(async () => treeTotal(processRows(), pid).total, { intervalMs: 1000, durationMs: SECONDS * 1000 })
      const typing = scenario.typing ? await typeAndTime(page) : []
      const { samples, errors } = await memory
      expect(errors.length).toBeLessThan(samples.length / 10)
      results.push({ scenario: scenario.name, memory: summarize(samples.map((s) => s.value)), ...(typing.length ? { latencyMs: summarize(typing) } : {}) })
    } finally {
      await closeApp(app)
    }
  })
}

test.afterAll(() => {
  if (results.length === 0) return
  const commit = execFileSync('git', ['rev-parse', '--short=8', 'HEAD'], { encoding: 'utf8' }).trim()
  const baseline: Baseline = { version: pkg.version, commit, createdAt: new Date().toISOString(), sizes: {}, scenarios: results }
  mkdirSync(OUT, { recursive: true })
  // Playwright starts a new worker after a failed test, so merge with scenarios an earlier worker wrote.
  const file = join(OUT, `baseline-${pkg.version}.json`)
  const earlier: Baseline | null = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) as Baseline : null
  const mine = new Set(results.map((r) => r.scenario))
  baseline.scenarios = [...(earlier?.scenarios ?? []).filter((r) => !mine.has(r.scenario)), ...results]
  writeFileSync(file, JSON.stringify(baseline, null, 2))
  writeFileSync(join(OUT, `baseline-${pkg.version}.md`), renderMarkdown(baseline))
})
