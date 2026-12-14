import { execFileSync } from 'node:child_process'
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

const withText = (second: number, id: string, text: string, extra: object = {}) => ({ type: 'user', timestamp: stamp(second), message: { content: [{ type: 'tool_result', tool_use_id: id, content: text }] }, ...extra })

/** Two helpers: one still writing (its records are stamped now) and one the session's log says finished. */
function seedHelpers(dir: string): void {
  const folder = join(dir, SESSION_ID, 'subagents')
  mkdirSync(folder, { recursive: true })
  const now = Date.now()
  const at = (secondsAgo: number): string => new Date(now - secondsAgo * 1000).toISOString()
  const reply = (secondsAgo: number, id: string, content: object[], tokens: number) => ({ type: 'assistant', isSidechain: true, timestamp: at(secondsAgo), message: { id, content, stop_reason: 'tool_use', usage: { output_tokens: tokens } } })
  const lines = (records: object[]): string => records.map((record) => JSON.stringify(record)).join('\n') + '\n'
  writeFileSync(join(folder, 'agent-arun.meta.json'), JSON.stringify({ agentType: 'worker', description: 'Edit the inventory spec', model: 'sonnet', worktreeBranch: 'worktree-agent-arun' }))
  writeFileSync(join(folder, 'agent-arun.jsonl'), lines([
    { type: 'user', isSidechain: true, timestamp: at(65), message: { content: 'Edit it' } },
    reply(5, 'm1', [{ type: 'tool_use', id: 't1', name: 'Edit', input: { file_path: 'tests/e2e/inventory.spec.ts' } }], 1234)
  ]))
  writeFileSync(join(folder, 'agent-adone.meta.json'), JSON.stringify({ agentType: 'Explore', description: 'Find the callers', model: 'haiku', finished: true }))
  writeFileSync(join(folder, 'agent-adone.jsonl'), lines([
    { type: 'user', isSidechain: true, timestamp: at(900), message: { content: 'Find them' } },
    { ...reply(800, 'm2', [{ type: 'text', text: 'Found.' }], 400), message: { id: 'm2', content: [{ type: 'text', text: 'Found.' }], stop_reason: 'end_turn', usage: { output_tokens: 400 } } }
  ]))
}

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
    { type: 'attachment', timestamp: stamp(0), attachment: { type: 'deferred_tools_delta', addedNames: [], pendingMcpServers: [], needsAuthMcpServers: [], failedMcpServers: [{ name: 'plan', errorCode: 'CONNECT_TIMEOUT', error: 'Version negotiation probe timed out after 5000ms' }] } },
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
    use(16, 'x1', 'Artifact', { file_path: join(sandbox.projectFolder, 'notes.md') }),
    withText(17, 'x1', 'Published notes at https://claude.ai/artifact/AAAAAAAAAAAAAAAAAAAAAA (Version 1)', { toolUseResult: { url: 'https://claude.ai/artifact/AAAAAAAAAAAAAAAAAAAAAA', title: 'Bug notes' } }),
    use(18, 'x2', 'Artifact', { url: 'https://claude.ai/artifact/AAAAAAAAAAAAAAAAAAAAAA', file_path: join(sandbox.projectFolder, 'notes.md') }),
    withText(19, 'x2', 'Updated the Artifact at https://claude.ai/artifact/AAAAAAAAAAAAAAAAAAAAAA (Version 2)'),
    { type: 'user', timestamp: stamp(19), message: { content: 'Also review https://dev.azure.com/Acme/Proj/_git/Platforms/pullrequest/42' } },
    { type: 'user', timestamp: stamp(20), message: { content: '<task-notification>\n<task-id>adone</task-id>\n<status>completed</status>\n<summary>Agent finished</summary>\n<usage><subagent_tokens>190400</subagent_tokens><tool_uses>9</tool_uses><duration_ms>125000</duration_ms></usage>\n</task-notification>' } },
    { type: 'ai-title', aiTitle: 'Look into the bug' }
  ]
  seedHelpers(dir)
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

/** A Claude session that has not made a to-do list, and Claude Code's settings with the to-do switches on or off. */
function seedListlessSession(sandbox: Sandbox, toolsOn: boolean): void {
  const dir = join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'))
  mkdirSync(dir, { recursive: true })
  const records = [{ type: 'user', timestamp: stamp(0), message: { content: 'Just answer' } }, { type: 'ai-title', aiTitle: 'Just answer' }]
  writeFileSync(join(dir, `${SESSION_ID}.jsonl`), records.map((record) => JSON.stringify(record)).join('\n') + '\n')
  mkdirSync(join(sandbox.claudeHome, '.claude'), { recursive: true })
  const env = toolsOn ? { CLAUDE_CODE_ENABLE_TODO_TOOLS: '1', CLAUDE_CODE_ENABLE_TASKS: '1' } : {}
  writeFileSync(join(sandbox.claudeHome, '.claude', 'settings.json'), JSON.stringify({ env }))
}

for (const toolsOn of [false, true]) {
  test(`an empty To-do card ${toolsOn ? 'stays plain when the to-do switches are on' : 'says the to-do switches are off and opens them'}`, async () => {
    const sandbox = createSandbox()
    seedListlessSession(sandbox, toolsOn)
    seedSettings(sandbox, { appearance: DESKTOP })
    const { app, page } = await launchApp(sandbox)
    try {
      await resumeSeeded(page)
      await page.keyboard.press('Control+Alt+i')
      const todo = page.locator('.side-panel [data-inv-card="todo"]')
      const open = todo.getByRole('button', { name: 'Open Claude Code features' })
      if (toolsOn) {
        await expect(todo).toContainText('No to-do list yet. The agent writes one', { timeout: 35_000 })
        await expect(todo).not.toContainText('are off')
        await expect(open).toHaveCount(0)
        return
      }
      await expect(todo).toContainText("Claude's to-do tools are off", { timeout: 35_000 })
      await open.click()
      await expect(page.locator('.set-row[data-feature="todo-tools"]')).toBeVisible()
    } finally {
      await closeApp(app)
    }
  })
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
    await expect(todo.locator('.inv-todos li')).toHaveText([/Find the bug/, /Fixing it/, /Ship/])

    const down = panel.locator('.inv-failed-server')
    await expect(down).toHaveCount(1)
    await expect(down).toContainText('Plan')
    await expect(down).toContainText('Not connected')
    await expect(panel.locator('.inv-conn-foot')).toContainText('Reconnect opens /mcp in this session')
    await expect(down.getByRole('button', { name: 'Reconnect Plan' })).toBeVisible()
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
    const artifact = panel.locator('[data-inv-card="artifacts"] .inv-artifact')
    await expect(artifact).toHaveCount(1)
    await expect(artifact).toContainText('Bug notes')
    await expect(artifact).toContainText('Updated 2 times')
    await expect(panel.locator('[data-inv-stat="artifacts"] .inv-stat-value')).toHaveText('1')
    await artifact.getByRole('button', { name: /Actions for Bug notes/ }).click()
    await expect(page.getByRole('menuitem', { name: 'Copy link' })).toBeVisible()
    await expect(page.getByRole('menuitem', { name: 'Open file in Files' })).toBeVisible()
    await page.keyboard.press('Escape')

    const pull = panel.locator('[data-inv-card="pulls"] .inv-pull')
    await expect(pull).toHaveCount(1)
    await expect(pull).toContainText('Proj/Platforms #42')
    await expect(pull.locator('.inv-host')).toHaveAttribute('title', 'Azure DevOps')
    await panel.getByRole('button', { name: 'Earlier (1)' }).click()
    await expect(panel.locator('[data-inv-stat="pulls"] .inv-stat-value')).toHaveText('1')
    await pull.getByRole('button', { name: /Actions for Proj\/Platforms #42/ }).click()
    await expect(page.getByRole('menuitem', { name: 'Open in browser' })).toBeVisible()
    await expect(page.getByRole('menuitem', { name: 'Copy link' })).toBeVisible()
    await page.keyboard.press('Escape')

    const helpers = panel.locator('.inv-helper')
    await expect(helpers).toHaveCount(2)
    await expect(helpers.nth(0)).toContainText('worker')
    await expect(helpers.nth(0)).toContainText('Editing inventory.spec.ts')
    await expect(helpers.nth(0)).toContainText('↓ 1.2k tokens')
    await expect(helpers.nth(1)).toContainText('Explore')
    await expect(helpers.nth(1)).toContainText('Find the callers')
    await expect(helpers.nth(1)).toContainText('2m 05s · 190.4k tokens')
    await expect(panel.locator('[data-inv-stat="helpers"] .inv-stat-value')).toHaveText('1')
    await expect(panel.locator('[data-inv-card="helpers"] .inv-card-count')).toHaveText('1 running')
    const elapsed = helpers.nth(0).locator('[data-helper-start]')
    const first = await elapsed.textContent()
    await expect.poll(async () => await elapsed.textContent()).not.toBe(first)
    await helpers.nth(0).locator('.inv-helper-row').click()
    await expect(helpers.nth(0)).toContainText('sonnet')
    await expect(helpers.nth(0)).toContainText('worktree-agent-arun')

    await panel.locator('#inv-continue').click()
    const handoff = page.getByRole('dialog', { name: 'Continue in a new session' })
    await expect(handoff.getByRole('textbox', { name: 'First message' })).toHaveValue(/2\. \[~\] Fix it/)
    await expect(handoff.getByRole('textbox', { name: 'First message' })).toHaveValue(/Files it created:\s+- notes\.md/)
    await handoff.getByRole('button', { name: 'Cancel' }).click()
    await expect(handoff).toBeHidden()
    await panel.locator('[data-inv-section="connectors"]').click()
    await expect(panel.locator('#inv-body-connectors')).toBeHidden()
    await expect.poll(() => settingsOf(sandbox).sidePanel?.inventoryFolded).toEqual(['connectors'])
    await panel.locator('[data-inv-stat="connectors"]').click()
    await expect(panel.locator('#inv-body-connectors')).toBeVisible()
    await expect.poll(() => settingsOf(sandbox).sidePanel?.inventoryFolded).toEqual([])

    await panel.locator('.inv-skill').click()
    await expect(page.getByRole('menuitem', { name: 'Copy skill name' })).toBeVisible()
    await page.keyboard.press('Escape')

    // Not a git repository, so there is no change to show: the file opens in Files, which offers the way back.
    const file = tree.getByRole('treeitem', { name: /^a\.ts, Edited/ })
    await expect(file).toHaveAttribute('aria-description', 'Open in Files')
    await file.click({ button: 'right' })
    await expect(page.getByRole('menuitem', { name: 'Show changes' })).toBeDisabled()
    await expect(page.getByRole('menuitem', { name: 'Open in Files' })).toBeEnabled()
    await page.keyboard.press('Escape')
    await file.focus()
    await page.keyboard.press('Enter')
    await expect(page.locator('.files-view')).toBeVisible()
    await expect(page.locator('.files-view').getByText('a.ts').first()).toBeVisible({ timeout: 20_000 })
    const back = page.locator('#files-return')
    await expect(back).toBeVisible()
    await back.click()
    await expect(page.locator('.files-view')).toBeHidden()
    // The chat comes back as it was left: the Changed filter still hides the file it only read.
    await expect(tree.getByRole('treeitem', { name: /^a\.ts/ })).toBeVisible()
    await expect(tree.getByRole('treeitem', { name: /^README\.md/ })).toHaveCount(0)
    await expect(panel.locator('[data-inv-filter="changed"]')).toHaveAttribute('aria-pressed', 'true')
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

test('files a script changed show from git, created and edited, tagged git', async () => {
  const sandbox = createSandbox()
  const log = seedSession(sandbox)
  const cwd = sandbox.projectFolder
  const git = (...args: string[]): string => execFileSync('git', ['-C', cwd, ...args], { encoding: 'utf8' })
  writeFileSync(join(cwd, 'same.md'), 'x\n', 'utf8')
  writeFileSync(join(cwd, 'earlier.md'), 'y\n', 'utf8')
  git('init', '-q')
  git('config', 'user.email', 'test@example.com')
  git('config', 'user.name', 'Test')
  git('add', '-A')
  const earlier = new Date(Date.now() - 3_600_000).toISOString()
  execFileSync('git', ['-C', cwd, 'commit', '-q', '-m', 'base'], { env: { ...process.env, GIT_AUTHOR_DATE: earlier, GIT_COMMITTER_DATE: earlier } })
  seedSettings(sandbox, { appearance: DESKTOP })
  const { app, page } = await launchApp(sandbox)
  try {
    await resumeSeeded(page)
    await page.keyboard.press('Control+Alt+i')
    const tree = page.locator('.side-panel').getByRole('tree', { name: 'Files' })
    await expect(tree.getByRole('treeitem', { name: /^README\.md, Read$/ })).toBeVisible({ timeout: 35_000 })

    // The tab records git's state as the session starts; what changes after that is the session's.
    await expect.poll(() => readFileSync(join(sandbox.userData, 'settings.json'), 'utf8').includes('"baseline"'), { timeout: 20_000 }).toBe(true)

    // The session runs a script that edits README.md and generates a migration; the log names neither change.
    const now = new Date().toISOString()
    appendFileSync(log, `${JSON.stringify({ type: 'assistant', timestamp: now, cwd, message: { content: [{ type: 'tool_use', id: 'py1', name: 'Bash', input: { command: 'python tools/fix.py', description: 'Apply the fix' } }] } })}\n`)
    writeFileSync(join(cwd, 'README.md'), '# App, fixed\n', 'utf8')
    mkdirSync(join(cwd, 'Migrations'), { recursive: true })
    writeFileSync(join(cwd, 'Migrations', '0001_Add.cs'), 'generated\n', 'utf8')
    // The command ends: only what was written while it ran is the session's.
    const done = new Date(Date.now() + 1_000).toISOString()
    appendFileSync(log, `${JSON.stringify({ type: 'user', timestamp: done, cwd, toolUseResult: { stdout: '' }, message: { content: [{ type: 'tool_result', tool_use_id: 'py1', content: '' }] } })}\n`)

    await expect(tree.getByRole('treeitem', { name: /^0001_Add\.cs, Created, changed by a script or tool/ })).toBeVisible({ timeout: 20_000 })
    await expect(tree.getByRole('treeitem', { name: /^README\.md, Edited, Read, changed by a script or tool/ })).toBeVisible()
    await expect(tree.locator('.inv-tag', { hasText: 'git' })).toHaveCount(2)

    // A click shows what the session changed in the file, over the chat; closing it leaves the chat as it was.
    const readme = tree.getByRole('treeitem', { name: /^README\.md/ })
    await expect(readme).toHaveAttribute('aria-description', 'Show changes')
    await readme.click()
    const dialog = page.getByRole('dialog', { name: /Changes in/ })
    await expect(dialog).toBeVisible()
    await expect(dialog.locator('.changes-row.current')).toHaveAttribute('data-path', 'README.md')
    await expect(dialog.locator('[data-diff="README.md"] .dv-code.add')).toHaveText('# App, fixed')
    // Opened to look: no commit, discard or revert until asked for.
    await expect(dialog.getByRole('button', { name: 'Commit', exact: true })).toBeHidden()
    await expect(dialog.getByRole('button', { name: 'Discard…' })).toBeHidden()
    await expect(dialog.getByRole('button', { name: 'Revert file' })).toBeHidden()
    await expect(dialog.getByRole('checkbox', { name: 'README.md' })).toBeHidden()
    await dialog.getByRole('button', { name: 'Review and commit' }).click()
    await expect(dialog.getByRole('button', { name: 'Commit', exact: true })).toBeVisible()
    await expect(dialog.getByLabel('Commit message')).toBeFocused()
    await expect(dialog.getByRole('button', { name: 'Review and commit' })).toBeHidden()
    await page.keyboard.press('Escape')
    await expect(dialog).toBeHidden()
    await expect(tree.getByRole('treeitem', { name: /^README\.md/ })).toBeVisible()

    // Files with nothing uncommitted say what became of their change since the session started.
    const record = (id: string, name: string, input: object, at = new Date().toISOString()): void => {
      appendFileSync(log, `${JSON.stringify({ type: 'assistant', timestamp: at, cwd, message: { content: [{ type: 'tool_use', id, name, input }] } })}\n`)
      appendFileSync(log, `${JSON.stringify({ type: 'user', timestamp: at, cwd, message: { content: [{ type: 'tool_result', tool_use_id: id, content: 'ok' }] } })}\n`)
    }
    record('e2', 'Edit', { file_path: join(cwd, 'same.md'), old_string: 'x', new_string: 'x' })
    record('w2', 'Write', { file_path: join(cwd, 'gone.txt'), content: 'brief\n' })
    // Edited in an earlier run of the chat, before this tab opened, and committed back then.
    record('e3', 'Edit', { file_path: join(cwd, 'earlier.md'), old_string: 'y', new_string: 'y' }, stamp(41))
    writeFileSync(join(cwd, 'src', 'a.ts'), 'export const a = 3\n', 'utf8')
    git('rm', '-q', 'notes.md')
    git('add', 'src/a.ts')
    git('commit', '-q', '-m', 'session work')
    await expect(tree.getByRole('treeitem', { name: /^gone\.txt/ })).toBeVisible({ timeout: 20_000 })

    const showFor = async (name: RegExp) => {
      await tree.getByRole('treeitem', { name }).click()
      await expect(dialog).toBeVisible()
      return dialog
    }
    let shown = await showFor(/^a\.ts/)
    await expect(shown.locator('.changes-file-head').first()).toContainText('Committed')
    await expect(shown.locator('.changes-notice')).toContainText('Nothing in a.ts is left uncommitted')
    await expect(shown.locator('[data-diff="src/a.ts"] .dv-code.add')).toHaveText('export const a = 3')
    await expect(shown.locator('[data-diff="src/a.ts"] .dv-code.del')).toHaveText('export const a = 2')
    // The file stays pinned on top of the list, so looking at another file and back is one click each way.
    const pinned = shown.getByRole('group', { name: 'From the chat' }).locator('.changes-row[data-pinned]')
    await expect(pinned).toHaveClass(/current/)
    await expect(pinned).toHaveAttribute('data-path', 'src/a.ts')
    await shown.locator('.changes-row[data-path="README.md"] .changes-pick').click()
    await expect(shown.locator('[data-diff="README.md"]')).toBeVisible()
    await expect(shown.locator('.changes-notice')).toBeHidden()
    await pinned.locator('.changes-pick').click()
    await expect(shown.locator('[data-diff="src/a.ts"] .dv-code.add')).toHaveText('export const a = 3')
    await page.keyboard.press('Escape')

    shown = await showFor(/^notes\.md/)
    await expect(shown.locator('.changes-notice')).toContainText('notes.md was deleted and the deletion is committed')
    await expect(shown.locator('[data-diff="notes.md"] .dv-code.del')).toHaveText('# Notes')
    await page.keyboard.press('Escape')

    shown = await showFor(/^same\.md/)
    await expect(shown.locator('.changes-notice')).toContainText('same.md is back as it was at')
    await expect(shown.getByText('No change to show.')).toBeVisible()
    await page.keyboard.press('Escape')

    shown = await showFor(/^gone\.txt/)
    await expect(shown.locator('.changes-notice')).toContainText('gone.txt no longer exists, and git did not hold it at')
    await page.keyboard.press('Escape')

    shown = await showFor(/^earlier\.md/)
    await expect(shown.locator('.changes-file-head').first()).toContainText('Before this tab')
    await expect(shown.locator('.changes-notice')).toContainText('The chat changed earlier.md before this tab opened at')
    await page.keyboard.press('Escape')
    await expect(dialog).toBeHidden()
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

test('In this chat cards move with Alt and the arrow keys, the order is saved and the summary tiles follow it', async () => {
  const sandbox = createSandbox()
  seedSession(sandbox)
  seedSettings(sandbox, { appearance: DESKTOP })
  const DEFAULT = ['todo', 'connectors', 'files', 'commands', 'skills', 'artifacts', 'pulls', 'helpers', 'ports']
  const cardOrder = (panel: ReturnType<Page['locator']>): Promise<string[]> => panel.locator('.inv-panel > .inv-card').evaluateAll((els) => els.map((el) => (el as HTMLElement).dataset.invCard ?? ''))
  const tileOrder = (panel: ReturnType<Page['locator']>): Promise<string[]> => panel.locator('.inv-summary > .inv-stat').evaluateAll((els) => els.map((el) => (el as HTMLElement).dataset.invStat ?? ''))

  const first = await launchApp(sandbox)
  try {
    await resumeSeeded(first.page)
    await first.page.keyboard.press('Control+Alt+i')
    const panel = first.page.locator('.side-panel')
    await expect(panel.locator('[data-inv-card="todo"] .inv-card-count')).toHaveText('1 of 3', { timeout: 35_000 })
    expect(await cardOrder(panel)).toEqual(DEFAULT)

    await panel.locator('[data-inv-grip="helpers"]').focus()
    await first.page.keyboard.press('Alt+ArrowUp')
    await expect(panel.locator('.inv-panel .sr-only[role="status"]')).toHaveText('Helpers moved to position 7 of 9')
    await expect(panel.locator('[data-inv-grip="helpers"]')).toBeFocused()
    for (let i = 0; i < 6; i += 1) await first.page.keyboard.press('Alt+ArrowUp')
    const moved = ['helpers', 'todo', 'connectors', 'files', 'commands', 'skills', 'artifacts', 'pulls', 'ports']
    await expect.poll(() => cardOrder(panel)).toEqual(moved)
    expect(await tileOrder(panel)).toEqual(moved)
    await expect.poll(() => settingsOf(sandbox).sidePanel?.inventoryOrder).toEqual(moved)
    await expect(panel.locator('.inv-panel .sr-only[role="status"]')).toHaveText('Helpers moved to position 1 of 9')
  } finally {
    await closeApp(first.app)
  }

  const next = await launchApp(sandbox)
  try {
    await resumeSeeded(next.page)
    await next.page.keyboard.press('Control+Alt+i')
    const panel = next.page.locator('.side-panel')
    await expect(panel.locator('[data-inv-card="todo"] .inv-card-count')).toHaveText('1 of 3', { timeout: 35_000 })
    const moved = ['helpers', 'todo', 'connectors', 'files', 'commands', 'skills', 'artifacts', 'pulls', 'ports']
    expect(await cardOrder(panel)).toEqual(moved)
    expect(await tileOrder(panel)).toEqual(moved)

    await panel.locator('[data-inv-more="helpers"]').click()
    await expect(next.page.getByRole('menuitem', { name: 'Move up' })).toBeDisabled()
    await next.page.getByRole('menuitem', { name: 'Reset order' }).click()
    await expect.poll(() => cardOrder(panel)).toEqual(DEFAULT)
    expect(await tileOrder(panel)).toEqual(DEFAULT)
    await expect.poll(() => settingsOf(sandbox).sidePanel?.inventoryOrder).toEqual(DEFAULT)
  } finally {
    await closeApp(next.app)
  }
})
