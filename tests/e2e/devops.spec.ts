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
    const brief = page.getByRole('main', { name: 'Board' })
    // Without the fixture the Board asks the real providers, which can take a while on a CI runner.
    await expect(brief.getByRole('button', { name: 'Refresh', exact: true })).toBeVisible({ timeout: 30_000 })
    expect(await page.evaluate(() => '__dawshaDevopsFake' in window)).toBe(false)
  } finally {
    await closeApp(app)
  }
})

test('Connected accounts shows sign-in states and saves board preferences', async () => {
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
    await page.getByRole('switch', { name: 'Show Smoke on the Board' }).uncheck()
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

test('the Board lists pull requests by what they need and stories by state', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1280, height: 820 }))
    await useFakeDevops(page)
    await page.evaluate(() => { localStorage.removeItem('dawsha.board.tab'); localStorage.removeItem('dawsha.board.filters') })
    await page.locator('#brief-button').click()
    const board = page.getByRole('main', { name: 'Board' })
    await expect(board.getByRole('button', { name: 'Refresh' })).toBeVisible()
    const needsYou = board.getByRole('region', { name: 'Needs you' })
    await expect(needsYou).toContainText('Make retries safe')
    await expect(needsYou).toContainText('Review the receipt summary')
    await expect(board.getByRole('region', { name: 'Waiting on others' })).toContainText('Document retry behavior')
    await expect(board.getByRole('region', { name: 'Ready to merge' })).toContainText('Add request tracing')
    await expect(needsYou.locator('.wb-count')).toHaveText('2')
    await expect(board.getByRole('tab', { name: /Pull requests/ }).locator('.wb-tab-count')).toHaveText('4')
    await expect(board.getByRole('listitem', { name: /Make retries safe/ })).toContainText('#19')
    const row = board.getByRole('listitem', { name: /Make retries safe/ })
    await row.focus()
    await page.keyboard.press('ArrowDown')
    await expect(board.getByRole('listitem', { name: /Review the receipt summary/ })).toBeFocused()
    await board.getByRole('tab', { name: /Stories and tasks/ }).click()
    const todo = board.getByRole('region', { name: 'To do' })
    await expect(todo).toContainText('Cover retry behavior')
    await expect(todo).toContainText('PR #42 Failed')
    await expect(board.getByRole('tab', { name: /Stories and tasks/ }).locator('.wb-tab-count')).toHaveText('1')
    await todo.getByRole('button', { name: /Cover retry behavior/ }).click()
    await expect(todo).toContainText('Reuse the request key.')
    await expect(todo.getByRole('button', { name: 'Start a session on this' })).toBeVisible()
    await expect(todo.getByRole('button', { name: /PR #42 Make retries safe/ })).toBeVisible()
    await expect(board).not.toContainText('Show receipts in Arabic')
    await board.getByRole('combobox', { name: 'Assigned to' }).selectOption('everyone')
    await expect(board.getByRole('region', { name: 'In progress' })).toContainText('Show receipts in Arabic')
    await expect(board).not.toContainText('Plan the refunds work')
    await board.getByRole('button', { name: 'All open' }).click()
    await expect(board).toContainText('Plan the refunds work')
    await board.getByRole('searchbox', { name: 'Search the board' }).fill('refunds')
    await expect(board.getByRole('listitem')).toHaveCount(1)
    await board.getByRole('tab', { name: /Pull requests/ }).click()
    await board.getByRole('searchbox', { name: 'Search the board' }).fill('19')
    await expect(board.getByRole('listitem')).toHaveCount(1)
    await expect(board.getByRole('listitem', { name: /Make retries safe/ })).toContainText('User Story #19')
    await board.getByRole('searchbox', { name: 'Search the board' }).fill('receipt')
    await expect(board.getByRole('listitem')).toHaveCount(1)
    await expect(board.getByRole('tab', { name: /Pull requests/ }).locator('.wb-tab-count')).toHaveText('1')
    await board.getByRole('button', { name: 'Mine', exact: true }).click()
    await expect(board).toContainText('Nothing matches these filters.')
    await board.getByRole('button', { name: 'Clear filters' }).click()
    await expect(board.getByRole('listitem', { name: /Make retries safe/ })).toBeVisible()
    const project = board.getByRole('combobox', { name: 'Project' })
    await project.selectOption({ label: 'Missing' })
    await expect(board).toContainText('Nothing matches these filters.')
    await project.selectOption({ label: 'Smoke' })
    await expect(board.getByRole('listitem', { name: /Make retries safe/ })).toBeVisible()
    await board.getByRole('tab', { name: /Stories and tasks/ }).click()
    await expect(project).toHaveValue('')
    await board.getByRole('tab', { name: /Pull requests/ }).click()
    await project.selectOption('')
    await board.getByRole('listitem', { name: /Review the receipt summary/ }).click()
    await expect(page.getByRole('main', { name: 'Pull request review' })).toBeVisible()
    await expect(page.locator('#review-back')).toHaveAccessibleName('Back to Board')
    await expect(page.getByRole('button', { name: 'Start a session on this' })).toBeVisible()
    await page.getByRole('button', { name: 'Side by side' }).click()
    await expect(page.getByRole('region', { name: 'Side-by-side diff' })).toContainText('request.key')
    await page.getByRole('button', { name: 'Unified', exact: true }).click()
  } finally {
    await closeApp(app)
  }
})
test('reviews a PR from Work with inline drafts, confirmations and a draft bar', async () => {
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
    const conversation = review.getByRole('region', { name: 'Conversation' })
    const draftBar = review.locator('.review-draftbar')
    await review.getByRole('button', { name: 'Request changes' }).click()
    await expect(review.getByRole('alert')).toHaveText('Add an overall comment or a line draft before requesting changes.')
    await expect(review.locator('#review-back')).toHaveAccessibleName('Back to Work')
    await expect(diff.locator('.review-line.context button')).toHaveCount(0)
    await page.keyboard.press('n')
    await expect(diff.getByRole('button', { name: /Maya.*on line/ })).toBeFocused()
    await page.keyboard.press('a')
    const approval = page.getByRole('alertdialog', { name: 'Approve for PR #42?' })
    await expect(approval).toContainText('Make retries safe')
    await approval.getByRole('button', { name: 'Cancel' }).click()
    await review.getByRole('button', { name: 'Reply', exact: true }).click()
    await review.getByRole('textbox', { name: 'Reply to Maya' }).fill('I will cover that.')
    await review.getByRole('button', { name: 'Add reply to review' }).click()
    await diff.getByRole('button', { name: 'Add comment on line 3', exact: true }).click()
    await diff.getByRole('textbox', { name: 'Comment on line 3' }).fill('Could we return the receipt too?')
    await diff.getByRole('button', { name: 'Add to review', exact: true }).click()
    await expect(draftBar).toContainText('2 comments ready to send')
    await draftBar.getByRole('button', { name: 'Submit review' }).click()
    const submit = page.getByRole('alertdialog', { name: 'Submit review for PR #42?' })
    await expect(submit).toContainText('Make retries safe')
    await expect(submit).toContainText('Could we return the receipt too?')
    await submit.getByRole('button', { name: 'Cancel' }).click()
    await expect(draftBar).toContainText('2 comments ready to send')
    await draftBar.getByRole('button', { name: 'Submit review' }).click()
    await submit.getByRole('button', { name: 'Submit review' }).click()
    await expect(draftBar).toHaveCount(0)
    await expect(diff).toContainText('I will cover that.')
    await expect(diff).toContainText('Could we return the receipt too?')
    await diff.getByRole('button', { name: 'Resolve', exact: true }).first().click()
    const resolve = page.getByRole('alertdialog', { name: 'Resolve thread on PR #42?' })
    await expect(resolve).toContainText('src/purchase.ts:2')
    await resolve.getByRole('button', { name: 'Resolve thread' }).click()
    await expect(diff).toContainText('resolved')
    await conversation.getByRole('button', { name: 'Run it again' }).click()
    const rerun = page.getByRole('alertdialog', { name: 'Rerun Desktop checks #29?' })
    await expect(rerun).toContainText('Pipeline 29 for PR #42')
    await rerun.getByRole('button', { name: 'Rerun pipeline' }).click()
    await expect(review.locator('.review-votes')).toContainText('Checks are running')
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
    await page.getByRole('listitem', { name: /Make retries safe/ }).click()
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
    await page.locator('#work-button').click()
    await page.getByRole('tab', { name: 'Pull requests' }).click()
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
    await page.getByRole('button', { name: 'Add to review', exact: true }).click()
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
    await expect(page.getByRole('region', { name: 'Unified diff' })).toContainText('too big to show')
    const summary = page.getByRole('region', { name: 'Conversation' })
    const unplaced = summary.getByRole('region', { name: 'Unplaced line drafts' })
    await expect(unplaced).toContainText('src/purchase.ts:3')
    await expect(unplaced).toContainText('Draft for the old line')
    for (const label of ['Approve', 'Request changes', 'Submit review']) {
      await page.getByRole('button', { name: label, exact: true }).click()
      await expect(page.getByRole('alert')).toHaveText(/Discard the drafts on changed lines/)
      await expect(unplaced).toBeFocused()
    }
    await unplaced.getByRole('button', { name: 'Discard draft' }).click()
    await expect(unplaced).toHaveCount(0)
    const outdated = summary.locator('[data-review-thread="PRRT_outdated"]')
    await expect(outdated).toContainText(/on an older version of src\/purchase.ts:2/i)
    await expect(summary.locator('[data-review-thread="issue-4"]').getByRole('button', { name: 'Reply' })).toHaveCount(0)
    await outdated.getByRole('button', { name: 'Reply', exact: true }).click()
    await outdated.getByRole('textbox', { name: 'Reply to Maya' }).fill('Reply on the old discussion')
    await outdated.getByRole('button', { name: 'Add reply to review' }).click()
    await page.locator('.review-draftbar').getByRole('button', { name: 'Submit review' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Submit review' }).click()
    await expect(outdated).toContainText('Reply on the old discussion')
    await outdated.getByRole('button', { name: 'Resolve', exact: true }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Resolve thread' }).click()
    await expect(outdated).toContainText('resolved')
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
