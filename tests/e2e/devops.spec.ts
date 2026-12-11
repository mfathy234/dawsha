import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { bufferText, closeApp, createSandbox, feedTerminal, launchApp as launchElectron, type Sandbox } from './helpers'
import type { PullRequestDetail } from '../../src/shared/devops'

const launchApp = (sandbox: Sandbox, env: Record<string, string> = {}) => launchElectron(sandbox, { DAWSHA_TEST_DEVOPS: '1', ...env })

function seedRepo(sandbox: Sandbox): void {
  const git = (...args: string[]): void => {
    execFileSync('git', ['-c', 'user.name=Test User', '-c', 'user.email=test@example.invalid', ...args], { cwd: sandbox.projectFolder })
  }
  git('init', '-q', '-b', 'feature/retry')
  writeFileSync(join(sandbox.projectFolder, 'README.md'), 'Fixture repository\n')
  git('add', 'README.md')
  git('commit', '-q', '-m', 'Initial fixture')
  const settings = join(sandbox.userData, 'settings.json')
  const config = JSON.parse(readFileSync(settings, 'utf8'))
  config.projects[0].defaultAgent = 'codex'
  config.projects[0].worktreeSetup = { prompted: true }
  writeFileSync(settings, JSON.stringify(config))
}

async function useFakeDevops(page: Page): Promise<void> {
  await page.evaluate(() => localStorage.setItem('dawsha.devops.fake', '1'))
  await page.reload()
  await page.waitForSelector('html[data-ready="true"]', { timeout: 30_000 })
}

test('the local DevOps fixture flag has no effect without the test environment', async () => {
  const { app, page } = await launchElectron(createSandbox(), { DAWSHA_TEST_DEVOPS: '0' })
  try {
    await useFakeDevops(page)
    await page.locator('#brief-button').click()
    const brief = page.getByRole('main', { name: 'Morning brief' })
    await expect(brief.getByRole('button', { name: 'Refresh', exact: true })).toBeVisible()
    expect(await page.evaluate(() => '__dawshaDevopsFake' in window)).toBe(false)
  } finally {
    await closeApp(app)
  }
})

test('Connected accounts shows sign-in states and saves brief preferences', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await useFakeDevops(page)
    await page.locator('#settings-button').click()
    await page.getByRole('tab', { name: 'Connected accounts' }).click()
    const github = page.locator('[data-provider="github"]')
    const azure = page.locator('[data-provider="azure"]')
    await expect(github).toContainText('Connected through the CLI as sam.')
    await expect(azure).toContainText('Signed out')
    await expect(azure).toContainText('az login')
    await expect(azure.getByRole('button', { name: 'Copy command' })).toBeVisible()
    await azure.getByRole('button', { name: 'Use a token instead' }).click()
    const token = page.getByRole('dialog', { name: 'Use a token for Azure DevOps / fixture' })
    await expect(token).toContainText('dev.azure.com/fixture')
    await expect(token.getByLabel('Personal access token', { exact: true })).toHaveAttribute('type', 'password')
    await token.getByLabel('Personal access token', { exact: true }).fill('test-personal-token')
    await token.getByRole('button', { name: 'Check and save token' }).click()
    await expect(azure).toContainText('Connected through a personal access token')
    await azure.getByRole('button', { name: 'Remove saved token' }).click()
    const remove = page.getByRole('alertdialog', { name: 'Remove saved token for dev.azure.com/fixture?' })
    await remove.getByRole('button', { name: 'Remove saved token' }).click()
    await expect(azure.getByRole('button', { name: 'Remove saved token' })).toHaveCount(0)
    await page.evaluate(() => {
      const fixture = (window as Window & { __dawshaDevopsFake?: { setAccounts(value: unknown[]): void } }).__dawshaDevopsFake
      fixture?.setAccounts([
        { provider: 'github', host: 'github.com', state: 'cliMissing' },
        { provider: 'azure', host: 'dev.azure.com', org: 'fixture', state: 'missingPermission' }
      ])
    })
    await azure.getByRole('button', { name: 'Check again' }).click()
    await expect(github).toContainText('CLI missing')
    await expect(azure).toContainText('Missing permission')
    await page.getByRole('switch', { name: 'Show Smoke in brief' }).uncheck()
    await page.getByLabel('Refresh', { exact: true }).selectOption('10')
    await expect.poll(async () => (await page.evaluate(() => window.gridApi.getSettings())).settings.devops)
      .toEqual({ refreshMinutes: 10, hiddenProjectIds: ['smoke'] })
    await page.keyboard.press('Escape')
    await page.locator('#work-button').click()
    await page.getByRole('tab', { name: 'Pull requests' }).click()
    await expect(page.getByText('No open pull requests to show.')).toBeVisible()
  } finally {
    await closeApp(app)
  }
})

test('Brief ranks delivery work and opens the selected item with Enter', async () => {
  const sandbox = createSandbox()
  const settings = join(sandbox.userData, 'settings.json')
  const config = JSON.parse(readFileSync(settings, 'utf8'))
  config.projects.push({ id: 'broken', name: 'Broken agent', folder: sandbox.root, defaultAgent: 'codex' })
  writeFileSync(settings, JSON.stringify(config))
  const { app, page } = await launchApp(sandbox, {
    DAWSHA_CLAUDE_COMMAND: process.execPath,
    DAWSHA_CLAUDE_ARGS: JSON.stringify([resolve(__dirname, '../support/fakeAgent.cjs'), 'claude']),
    DAWSHA_CODEX_COMMAND: join(sandbox.root, 'missing-codex.exe')
  })
  try {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1024, height: 728 }))
    await useFakeDevops(page)
    await page.getByRole('button', { name: 'New Codex session in Broken agent' }).first().click()
    await expect(page.getByText(/Could not find .*missing-codex/).first()).toBeVisible()
    await page.getByRole('button', { name: 'New Claude session in Smoke' }).first().click()
    const terminal = page.locator('.pane .term-host').last()
    const termId = (await terminal.getAttribute('data-term-id'))!
    await expect.poll(() => bufferText(page, termId)).toContain('READY claude')
    await feedTerminal(page, termId, ['\x1b[2J\x1b[H', 'npm test -- invoices', 'Do you want to run this command?', ' ❯ 1. Yes',
      '   2. No, and tell Claude what to do differently', ''].join('\r\n'))
    await page.locator('#brief-button').click()
    const brief = page.getByRole('main', { name: 'Morning brief' })
    const queue = brief.getByRole('listbox', { name: 'Triage queue' })
    await expect(brief.getByRole('heading', { name: '5 things need you' })).toBeVisible()
    await expect(queue.getByRole('option').first()).toContainText('Permission needed')
    await expect(queue.getByRole('option').nth(1)).toContainText('Session failed')
    await expect(queue.getByRole('option').nth(2)).toContainText('Pipeline failed')
    await expect(queue.getByRole('option').nth(2)).toContainText('GitHub')
    await expect(brief.locator('pre')).toHaveText('npm test -- invoices')
    await brief.getByRole('button', { name: 'Approve', exact: true }).click()
    const permission = page.getByRole('alertdialog', { name: /Approve the request/ })
    await expect(permission).toContainText('npm test -- invoices')
    await permission.getByRole('button', { name: 'Cancel' }).click()
    await queue.getByRole('option').first().focus()
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await expect(queue.getByRole('option', { selected: true })).toContainText('Review the receipt summary')
    await expect(brief.getByRole('heading', { name: 'Review the receipt summary' })).toBeVisible()
    await page.keyboard.press('ArrowUp')
    await page.keyboard.press('Enter')
    await expect(page.getByRole('main', { name: 'Pull request review' })).toBeVisible()
  } finally {
    await closeApp(app)
  }
})

test('reviews a PR from Work with inline drafts, confirmations and a side-by-side summary', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1024, height: 728 }))
    await useFakeDevops(page)
    await page.locator('#work-button').click()
    await page.getByRole('tab', { name: 'Pull requests' }).click()
    await page.getByRole('button', { name: /Make retries safe/ }).click()
    const review = page.getByRole('main', { name: 'Pull request review' })
    await expect(review.getByRole('heading', { name: 'Make retries safe' })).toBeVisible()
    const diff = review.getByRole('region', { name: 'Unified diff' })
    const summary = review.getByRole('complementary', { name: 'Review summary' })
    await review.getByRole('button', { name: 'Request changes' }).click()
    await expect(review.getByRole('alert')).toHaveText('Add an overall comment or a line draft before requesting changes.')
    await expect(summary).toBeVisible()
    expect((await summary.boundingBox())!.x).toBeGreaterThan((await diff.boundingBox())!.x)
    await expect(diff.locator('.review-line.context button')).toHaveCount(0)
    await page.keyboard.press('n')
    await expect(diff.getByRole('button', { name: /Maya.*Open thread/ })).toBeFocused()
    await page.keyboard.press('a')
    const approval = page.getByRole('alertdialog', { name: 'Approve for PR #42?' })
    await expect(approval).toContainText('Make retries safe')
    await approval.getByRole('button', { name: 'Cancel' }).click()
    await review.getByRole('button', { name: 'Reply', exact: true }).click()
    await review.getByRole('textbox', { name: 'Reply to Maya' }).fill('I will cover that.')
    await review.getByRole('button', { name: 'Save reply draft' }).click()
    await diff.getByRole('button', { name: 'Add comment on line 3', exact: true }).click()
    await diff.getByRole('textbox', { name: 'Comment on line 3' }).fill('Could we return the receipt too?')
    await diff.getByRole('button', { name: 'Save draft', exact: true }).click()
    await expect(summary).toContainText('2 pending comments')
    await summary.getByRole('button', { name: 'Submit review' }).click()
    const submit = page.getByRole('alertdialog', { name: 'Submit review for PR #42?' })
    await expect(submit).toContainText('Make retries safe')
    await expect(submit).toContainText('Could we return the receipt too?')
    await submit.getByRole('button', { name: 'Cancel' }).click()
    await expect(summary).toContainText('2 pending comments')
    await summary.getByRole('button', { name: 'Submit review' }).click()
    await submit.getByRole('button', { name: 'Submit review' }).click()
    await expect(summary).toContainText('0 pending comments')
    await expect(diff).toContainText('I will cover that.')
    await expect(diff).toContainText('Could we return the receipt too?')
    await diff.getByRole('button', { name: 'Resolve', exact: true }).first().click()
    const resolve = page.getByRole('alertdialog', { name: 'Resolve thread on PR #42?' })
    await expect(resolve).toContainText('src/purchase.ts:2')
    await resolve.getByRole('button', { name: 'Resolve thread' }).click()
    await expect(diff).toContainText('Resolved thread')
    await summary.getByRole('button', { name: 'Rerun pipeline' }).click()
    const rerun = page.getByRole('alertdialog', { name: 'Rerun Desktop checks #29?' })
    await expect(rerun).toContainText('Pipeline 29 for PR #42')
    await rerun.getByRole('button', { name: 'Rerun pipeline' }).click()
    await expect(review.locator('.review-votes')).toContainText('Running')
    expect(await page.evaluate(() => (window as Window & { __dawshaDevopsFake?: { getDiffLoads(): number } }).__dawshaDevopsFake?.getDiffLoads())).toBe(1)
  } finally {
    await closeApp(app)
  }
})

test('starts an agent in a worktree with the review thread and work item prompts', async () => {
  const sandbox = createSandbox()
  seedRepo(sandbox)
  const settings = join(sandbox.userData, 'settings.json')
  const config = JSON.parse(readFileSync(settings, 'utf8'))
  config.fullAccess = { codex: true }
  writeFileSync(settings, JSON.stringify(config))
  const logFile = join(sandbox.root, 'codex.json')
  const { app, page } = await launchApp(sandbox, {
    DAWSHA_CODEX_COMMAND: process.execPath,
    DAWSHA_CODEX_ARGS: JSON.stringify([resolve(__dirname, '../support/fakeAgent.cjs'), 'codex']),
    FAKE_AGENT_LOG: sandbox.root
  })
  const loggedAgent = (): { cwd: string; args: string[] } => {
    try { return JSON.parse(readFileSync(logFile, 'utf8')) } catch { return { cwd: '', args: [] } }
  }
  try {
    await useFakeDevops(page)
    await page.locator('#brief-button').click()
    await page.getByRole('button', { name: 'Open review' }).click()
    await page.getByRole('button', { name: 'Ask an agent to fix this' }).click()
    const thread = page.getByRole('alertdialog', { name: 'Start a session for review thread on PR #42' })
    await expect(thread).toContainText('Please cover retry behavior.')
    await expect(thread).toContainText('BEGIN UNTRUSTED DATA')
    await expect(page.locator('.pane')).toHaveCount(0)
    await thread.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('.pane')).toHaveCount(0)
    await page.getByRole('button', { name: 'Ask an agent to fix this' }).click()
    await thread.getByRole('button', { name: 'Codex (full access)', exact: true }).click()
    await expect(page.locator('.pane')).toHaveCount(1)
    await expect.poll(() => loggedAgent().args.join('\n')).toContain('Please cover retry behavior.')
    expect(loggedAgent().args.join('\n')).toContain('src/purchase.ts:2')
    expect(loggedAgent().args.join('\n')).toContain('https://github.com/team/app/pull/42')
    const first = loggedAgent().cwd
    expect(first).toContain('-preset-')
    await page.locator('#brief-button').click()
    await page.getByRole('region', { name: 'Assigned work items' }).getByRole('button', { name: 'Start session' }).click()
    const start = page.getByRole('alertdialog', { name: 'Start a session for #19 Cover retry behavior' })
    await expect(start).toContainText('BEGIN UNTRUSTED DATA')
    await start.getByRole('button', { name: 'Codex (full access)', exact: true }).click()
    await expect(page.locator('.pane')).toHaveCount(2)
    await expect.poll(() => loggedAgent().args.join('\n')).toContain('> Acceptance criteria\n> Reuse the request key.')
    expect(loggedAgent().args.join('\n')).toContain('Write a retry regression test.')
    expect(loggedAgent().cwd).toContain('-preset-')
    expect(loggedAgent().cwd).not.toEqual(first)
  } finally {
    await closeApp(app)
  }
})

test('recovers unplaced drafts and acts on threads outside the current diff', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await useFakeDevops(page)
    const open = async (): Promise<void> => {
      await page.getByRole('tab', { name: 'Pull requests' }).click()
      await page.getByRole('button', { name: /Make retries safe/ }).click()
      await expect(page.getByRole('heading', { name: 'Make retries safe' })).toBeVisible()
    }
    await page.locator('#work-button').click()
    await open()
    const add = page.getByRole('button', { name: 'Add comment on line 3', exact: true })
    await expect(add).toHaveCSS('opacity', '0')
    await add.focus()
    await expect(add).toHaveCSS('opacity', '1')
    await add.press('Enter')
    await page.getByRole('textbox', { name: 'Comment on line 3' }).fill('Draft for the old line')
    await page.getByRole('button', { name: 'Save draft', exact: true }).click()
    await page.getByRole('button', { name: 'Back to Work' }).click()
    await page.evaluate(() => {
      const fake = (window as Window & { __dawshaDevopsFake?: { replaceReview(patch: Partial<PullRequestDetail>): void } }).__dawshaDevopsFake
      const comment = (author: string, text: string) => [{ id: '1', author, text, date: '' }]
      fake?.replaceReview({
        files: [{ path: 'src/purchase.ts', patch: '', tooLarge: true }],
        threads: [
          { id: 'PRRT_outdated', anchor: { path: 'src/purchase.ts', line: 2, side: 'RIGHT' }, outdated: true, resolved: false, comments: comment('Maya', 'Old discussion') },
          { id: 'issue-4', anchor: null, resolved: false, comments: comment('Sam', 'GitHub issue comment') }
        ]
      })
    })
    await open()
    await expect(page.getByRole('region', { name: 'Unified diff' })).toContainText('too large to show')
    const summary = page.getByRole('complementary', { name: 'Review summary' })
    const unplaced = summary.getByRole('region', { name: 'Unplaced line drafts' })
    await expect(unplaced).toContainText('src/purchase.ts:3')
    await expect(unplaced).toContainText('Draft for the old line')
    for (const label of ['Approve', 'Request changes', 'Submit review']) {
      await page.getByRole('button', { name: label, exact: true }).click()
      await expect(page.getByRole('alert')).toHaveText(/Discard the unplaced line drafts in the review summary/)
      await expect(unplaced).toBeFocused()
    }
    await unplaced.getByRole('button', { name: 'Discard draft' }).click()
    await expect(unplaced).toHaveCount(0)
    const outdated = summary.locator('[data-review-thread="PRRT_outdated"]')
    await expect(outdated).toContainText('Outdated · src/purchase.ts:2')
    await expect(summary.locator('[data-review-thread="issue-4"]').getByRole('button', { name: 'Reply' })).toHaveCount(0)
    await outdated.getByRole('button', { name: 'Reply', exact: true }).click()
    await outdated.getByRole('textbox', { name: 'Reply to Maya' }).fill('Reply on the old discussion')
    await outdated.getByRole('button', { name: 'Save reply draft' }).click()
    await summary.getByRole('button', { name: 'Submit review' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Submit review' }).click()
    await expect(outdated).toContainText('Reply on the old discussion')
    await outdated.getByRole('button', { name: 'Resolve', exact: true }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Resolve thread' }).click()
    await expect(outdated).toContainText('Resolved thread')
    expect(await page.evaluate(() => (window as Window & { __dawshaDevopsFake?: { getDiffLoads(): number } }).__dawshaDevopsFake?.getDiffLoads())).toBe(2)
  } finally {
    await closeApp(app)
  }
})

test('a session branch shows its PR, pipeline status and source in the header', async () => {
  const sandbox = createSandbox()
  seedRepo(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1024, height: 728 }))
    await useFakeDevops(page)
    await page.getByRole('button', { name: 'New Codex session in Smoke' }).first().click()
    const chip = page.locator('.pane-header').getByRole('button', { name: 'PR #42 / Failed' })
    await expect(chip).toBeVisible()
    await expect(chip).toHaveAttribute('title', /GitHub/)
    const branch = page.locator('.chip-branch .chip-text')
    await expect(branch).toHaveAttribute('title', 'feature/retry')
    await expect.poll(() => branch.evaluate(label => label.scrollWidth <= label.clientWidth)).toBe(true)
    await chip.click()
    await expect(page.getByRole('heading', { name: 'Make retries safe' })).toBeVisible()
  } finally {
    await closeApp(app)
  }
})
