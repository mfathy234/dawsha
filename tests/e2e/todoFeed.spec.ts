import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const SESSION_ID = '55555555-6666-4777-8888-999999999999'
const stamp = (second: number): string => new Date(Date.UTC(2026, 11, 1, 9, 0, second)).toISOString()
const use = (second: number, id: string, name: string, input: object) => ({ type: 'assistant', timestamp: stamp(second), message: { content: [{ type: 'tool_use', id, name, input }] } })

const todos = (...status: string[]): object => ({
  todos: status.map((value, index) => ({ content: `Step ${index + 1}`, activeForm: `Doing step ${index + 1}`, status: value }))
})

function seed(sandbox: ReturnType<typeof createSandbox>): string {
  const dir = join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'))
  mkdirSync(dir, { recursive: true })
  const log = join(dir, `${SESSION_ID}.jsonl`)
  const records = [
    { type: 'user', timestamp: stamp(0), message: { content: 'Plan the work' } },
    use(1, 't1', 'TodoWrite', todos('completed', 'in_progress', 'pending', 'pending')),
    { type: 'ai-title', aiTitle: 'Plan the work' }
  ]
  writeFileSync(log, records.map((record) => JSON.stringify(record)).join('\n') + '\n')
  return log
}

test('a session with a to-do list shows its progress on the tab, the sidebar row and the Board card', async () => {
  const sandbox = createSandbox()
  const log = seed(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.keyboard.press('Control+Shift+R')
    await expect(page.locator('.rp-row')).toHaveCount(1)
    await page.keyboard.press('Enter')
    await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })

    await expect(page.locator('.sess-row .sess-plan-n').first()).toHaveText('1/4', { timeout: 35_000 })
    await expect(page.locator('.sess-row .sess-plan').first()).toHaveAttribute('title', 'Doing step 2 · 1 of 4 done')

    await page.locator('#layout-board').click()
    const todo = page.locator('.board-card .board-card-todo')
    await expect(todo).toBeVisible()
    await expect(todo.locator('.board-card-todo-step')).toHaveText('Doing step 2')
    await expect(todo.locator('.board-card-todo-count')).toHaveText('1 of 4')

    appendFileSync(log, JSON.stringify(use(40, 't2', 'TodoWrite', todos('completed', 'completed', 'completed', 'completed'))) + '\n')
    await expect(todo.locator('.board-card-todo-count')).toHaveText('4 of 4', { timeout: 20_000 })
    await expect(todo.locator('.board-card-todo-step')).toHaveText('All 4 steps done')
    await expect(page.locator('.sess-row .sess-plan.complete')).toHaveCount(1)
    await page.locator('#layout-panel').click()
    const chip = page.locator('.pane-strip .strip-tab .strip-plan')
    await expect(chip).toHaveText('4/4')
    await expect(chip).toHaveClass(/complete/)
    await expect(chip).toHaveAttribute('title', 'All 4 steps done')
  } finally {
    await closeApp(app)
  }
})

test('a session without a to-do list shows no chip', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.getByRole('button', { name: /^New (Claude|Codex|Gemini) session in Smoke$/ }).click()
    await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
    await page.waitForTimeout(6000)
    await expect(page.locator('.strip-plan')).toHaveCount(0)
    await expect(page.locator('.sess-plan')).toHaveCount(0)
  } finally {
    await closeApp(app)
  }
})
