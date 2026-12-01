import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

const SESSION_ID = '44444444-5555-4666-8777-888888888888'
const DESKTOP = { panes: 'quiet', frame: 'sidebar', tone: 'warm' }

const stamp = (second: number): string => new Date(Date.UTC(2026, 10, 30, 9, 0, second)).toISOString()
const settingsOf = (sandbox: Sandbox): Record<string, any> => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8'))

function seedSettings(sandbox: Sandbox, patch: Record<string, unknown>): void {
  const file = join(sandbox.userData, 'settings.json')
  writeFileSync(file, JSON.stringify({ ...JSON.parse(readFileSync(file, 'utf8')), ...patch }), 'utf8')
}

const use = (second: number, id: string, name: string, input: object) => ({ type: 'assistant', timestamp: stamp(second), message: { content: [{ type: 'tool_use', id, name, input }] } })
const done = (second: number, id: string, extra: object = {}, isError = false) => ({
  type: 'user',
  timestamp: stamp(second),
  message: { content: [{ type: 'tool_result', tool_use_id: id, content: 'ok', ...(isError ? { is_error: true } : {}) }] },
  ...extra
})

/** A Claude session that planned, called two connectors, read, edited and wrote files and used a skill. */
function seedSession(sandbox: Sandbox): string {
  const dir = join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'))
  mkdirSync(dir, { recursive: true })
  mkdirSync(join(sandbox.projectFolder, 'src'), { recursive: true })
  const code = join(sandbox.projectFolder, 'src', 'a.ts')
  const notes = join(sandbox.projectFolder, 'notes.md')
  const readme = join(sandbox.projectFolder, 'README.md')
  writeFileSync(code, 'export const a = 2\n', 'utf8')
  writeFileSync(notes, '# Notes\n', 'utf8')
  writeFileSync(readme, '# App\n', 'utf8')
  const records = [
    { type: 'user', timestamp: stamp(0), message: { content: 'Look into the bug' } },
    use(1, 't1', 'TodoWrite', { todos: [{ content: 'Find the bug', status: 'completed' }, { content: 'Fix it', activeForm: 'Fixing it', status: 'in_progress' }, { content: 'Ship', status: 'pending' }] }),
    use(2, 'm1', 'mcp__claude_ai_Gmail__search_threads', { query: 'from:support' }),
    done(3, 'm1'),
    use(4, 'm2', 'mcp__claude_ai_Gmail__get_thread', { threadId: 'thread-9' }),
    done(5, 'm2', {}, true),
    use(6, 'g1', 'mcp__plugin_github_github__get_me', {}),
    done(7, 'g1'),
    use(8, 'r1', 'Read', { file_path: readme }),
    done(9, 'r1'),
    use(10, 'e1', 'Edit', { file_path: code, old_string: 'a = 1', new_string: 'a = 2' }),
    done(11, 'e1'),
    use(12, 'w1', 'Write', { file_path: notes, content: '# Notes\n' }),
    done(13, 'w1', { toolUseResult: { type: 'create' } }),
    use(14, 's1', 'Skill', { skill: 'frontend-design' }),
    done(15, 's1'),
    { type: 'ai-title', aiTitle: 'Look into the bug' }
  ]
  const log = join(dir, `${SESSION_ID}.jsonl`)
  writeFileSync(log, records.map((record) => JSON.stringify(record)).join('\n') + '\n')
  return log
}

/** The session keeps working: it reads a.ts again, writes a new file and calls GitHub again. */
function moreWork(sandbox: Sandbox, log: string): void {
  const code = join(sandbox.projectFolder, 'src', 'a.ts')
  const fresh = join(sandbox.projectFolder, 'live.md')
  writeFileSync(fresh, '# Live\n', 'utf8')
  const records = [
    use(30, 'r9', 'Read', { file_path: code }),
    done(31, 'r9'),
    use(32, 'w9', 'Write', { file_path: fresh, content: '# Live\n' }),
    done(33, 'w9', { toolUseResult: { type: 'create' } }),
    use(34, 'g9', 'mcp__plugin_github_github__list_issues', { query: 'bug' }),
    done(35, 'g9')
  ]
  appendFileSync(log, records.map((record) => JSON.stringify(record)).join('\n') + '\n')
}

/** The session works through the shell only: it reads with cat, writes with a redirect, and a test run fails. */
function shellWork(sandbox: Sandbox, log: string): void {
  const cwd = sandbox.projectFolder
  const shell = (second: number, id: string, command: string, description = '') => ({ ...use(second, id, 'Bash', { command, ...(description ? { description } : {}) }), cwd })
  const records = [
    shell(40, 'b1', 'cat README.md', 'Read the readme'),
    { ...done(41, 'b1'), cwd },
    shell(42, 'b2', 'echo "# Shell" > shell.md'),
    { ...done(43, 'b2'), cwd },
    shell(44, 'b3', 'npm test', 'Run the tests'),
    { ...done(45, 'b3', {}, true), cwd }
  ]
  appendFileSync(log, records.map((record) => JSON.stringify(record)).join('\n') + '\n')
}

async function resumeSeeded(page: Page): Promise<void> {
  await page.keyboard.press('Control+Shift+R')
  await expect(page.locator('.rp-row')).toHaveCount(1)
  await page.keyboard.press('Enter')
  await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
}

test('Ctrl+Alt+I shows what the chat used: to-do, connectors with their calls, a file tree and skills', async () => {
  const sandbox = createSandbox()
  seedSession(sandbox)
  seedSettings(sandbox, { appearance: DESKTOP })
  const { app, page } = await launchApp(sandbox)
  try {
    await resumeSeeded(page)
    await page.keyboard.press('Control+Alt+i')
    const panel = page.locator('.side-panel')
    await expect(panel).toBeVisible()
    await expect(panel.getByRole('tab', { name: /^In this chat/ })).toHaveAttribute('aria-selected', 'true')

    const todo = panel.locator('[data-inv-card="todo"]')
    await expect(todo.locator('.inv-card-count')).toHaveText('1 of 3', { timeout: 35_000 })
    await expect(todo.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '1')
    await expect(panel.locator('[data-inv-stat="connectors"] .inv-stat-value')).toHaveText('3')
    await expect(panel.locator('[data-inv-stat="files"] .inv-stat-value')).toHaveText('3')
    await expect(todo.locator('.chat-todos li')).toHaveText([/Find the bug/, /Fixing it/, /Ship/])

    const connectors = panel.locator('.inv-conn-row')
    await expect(connectors).toHaveCount(2)
    await expect(connectors.nth(0)).toContainText('GitHub')
    await expect(connectors.nth(1)).toContainText('Gmail')
    await expect(connectors.nth(1)).toContainText('2 calls')
    await expect(connectors.nth(1)).toContainText('1 failed')
    await connectors.nth(1).click()
    await expect(connectors.nth(1)).toHaveAttribute('aria-expanded', 'true')
    const calls = panel.locator('.inv-call')
    await expect(calls).toHaveCount(2)
    await expect(calls.nth(0)).toContainText('get thread')
    await expect(calls.nth(0)).toContainText('thread-9')
    await expect(calls.nth(0)).toHaveClass(/failed/)
    await expect(calls.nth(1)).toContainText('search threads')

    const tree = panel.getByRole('tree', { name: 'Files' })
    await expect(tree.getByRole('treeitem')).toHaveCount(4)
    await expect(tree.getByRole('treeitem', { name: /^notes\.md, Created/ })).toBeVisible()
    await expect(tree.getByRole('treeitem', { name: /^a\.ts, Edited/ })).toBeVisible()
    await expect(tree.getByRole('treeitem', { name: /^README\.md, Read/ })).toBeVisible()

    await panel.locator('[data-inv-filter="changed"]').click()
    await expect(tree.getByRole('treeitem', { name: /^README\.md/ })).toHaveCount(0)
    await expect(tree.getByRole('treeitem', { name: /^notes\.md/ })).toBeVisible()

    await expect(panel.locator('.inv-skill')).toContainText('frontend-design')

    await panel.locator('[data-inv-section="connectors"]').click()
    await expect(panel.locator('#inv-body-connectors')).toBeHidden()
    await expect.poll(() => settingsOf(sandbox).sidePanel?.inventoryFolded).toEqual(['connectors'])
    await panel.locator('[data-inv-stat="connectors"]').click()
    await expect(panel.locator('#inv-body-connectors')).toBeVisible()
    await expect.poll(() => settingsOf(sandbox).sidePanel?.inventoryFolded).toEqual([])

    await panel.locator('.inv-skill').click()
    await expect(page.getByRole('menuitem', { name: 'Copy skill name' })).toBeVisible()
    await page.keyboard.press('Escape')

    const file = tree.getByRole('treeitem', { name: /^a\.ts/ })
    await file.focus()
    await page.keyboard.press('Enter')
    await expect(page.locator('.files-view')).toBeVisible()
    await expect(page.locator('.files-view').getByText('a.ts').first()).toBeVisible({ timeout: 20_000 })
  } finally {
    await closeApp(app)
  }
})

for (const motion of [true, false]) {
  test(`live activity ${motion ? 'slides in new rows and marks rows touched again' : 'stays still when the setting is off'}`, async () => {
    const sandbox = createSandbox()
    const log = seedSession(sandbox)
    seedSettings(sandbox, { appearance: DESKTOP, liveActivityMotion: motion })
    const { app, page } = await launchApp(sandbox)
    try {
      await resumeSeeded(page)
      await page.keyboard.press('Control+Alt+i')
      const panel = page.locator('.side-panel')
      const tree = panel.getByRole('tree', { name: 'Files' })
      await expect(tree.getByRole('treeitem', { name: /^a\.ts/ })).toBeVisible({ timeout: 35_000 })
      await expect(panel.locator('.inv-live')).toHaveCount(0)

      moreWork(sandbox, log)
      const fresh = tree.getByRole('treeitem', { name: /^live\.md, Created/ })
      await expect(fresh).toBeVisible({ timeout: 15_000 })
      await expect(panel.locator('[data-inv-stat="files"] .inv-stat-value')).toHaveText('4')
      const again = tree.getByRole('treeitem', { name: /^a\.ts/ })
      const github = panel.locator('.inv-conn', { hasText: 'GitHub' })
      if (motion) {
        await expect(fresh).toHaveClass(/inv-live/)
        await expect(again).toHaveClass(/inv-live/)
        await expect(github).toHaveClass(/inv-live/)
        await expect(tree.getByRole('treeitem', { name: /^README\.md/ })).not.toHaveClass(/inv-live/)
      } else {
        await expect(panel.locator('.inv-live, .inv-enter, .inv-pulse, .inv-bump')).toHaveCount(0)
      }
    } finally {
      await closeApp(app)
    }
  })
}

test('a session that works through the shell shows its commands and the files they touched, live', async () => {
  const sandbox = createSandbox()
  const log = seedSession(sandbox)
  seedSettings(sandbox, { appearance: DESKTOP })
  const { app, page } = await launchApp(sandbox)
  try {
    await resumeSeeded(page)
    await page.keyboard.press('Control+Alt+i')
    const panel = page.locator('.side-panel')
    const commands = panel.locator('[data-inv-card="commands"]')
    await expect(commands.locator('.inv-quiet')).toHaveText('No commands run yet.', { timeout: 35_000 })

    shellWork(sandbox, log)
    await expect(panel.locator('[data-inv-stat="commands"] .inv-stat-value')).toHaveText('3', { timeout: 15_000 })
    await expect(commands.locator('.inv-card-count')).toHaveText('3 · 1 failed')
    const rows = commands.locator('.inv-cmd')
    await expect(rows).toHaveCount(3)
    await expect(rows.nth(0)).toContainText('Run the tests')
    await expect(rows.nth(0)).toContainText('npm test')
    await expect(rows.nth(0)).toHaveClass(/failed/)
    await expect(rows.nth(2)).toContainText('Read the readme')
    await expect(rows.nth(0)).toHaveClass(/inv-live/)

    const tree = panel.getByRole('tree', { name: 'Files' })
    await expect(tree.getByRole('treeitem', { name: /^shell\.md, Edited, touched through a shell command/ })).toBeVisible()
    // README.md was read with the Read tool before, so it is not marked as shell-only.
    await expect(tree.getByRole('treeitem', { name: /^README\.md, Read$/ })).toBeVisible()

    await rows.nth(0).locator('.inv-cmd-row').click()
    await expect(page.getByRole('menuitem', { name: 'Copy command' })).toBeVisible()
    await page.keyboard.press('Escape')
  } finally {
    await closeApp(app)
  }
})

test('the Live activity setting turns the motion off and on', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.keyboard.press('Control+,')
    const toggle = page.locator('#live-activity-motion')
    await expect(toggle).toHaveAttribute('aria-checked', 'true')
    await toggle.click()
    await expect(toggle).toHaveAttribute('aria-checked', 'false')
    await expect.poll(() => settingsOf(sandbox).liveActivityMotion).toBe(false)
    await toggle.click()
    await expect.poll(() => settingsOf(sandbox).liveActivityMotion).toBe(true)
  } finally {
    await closeApp(app)
  }
})
