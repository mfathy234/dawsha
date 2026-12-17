import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { activeTermId, bufferText, closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

const AGENT = resolve(__dirname, '../support/fakeAgy.cjs')
const CONVERSATION = '7c1d2e3f-4a50-4b61-9c72-83a4b5c6d7e8'
const line = (record: unknown): string => JSON.stringify(record) + '\n'

function agyEnv(): Record<string, string> {
  return { DAWSHA_AGY_COMMAND: process.execPath, DAWSHA_AGY_ARGS: JSON.stringify([AGENT]), FAKE_AGY_ID: CONVERSATION }
}

function useAgyDefault(sandbox: Sandbox): void {
  const file = join(sandbox.userData, 'settings.json')
  const settings = JSON.parse(readFileSync(file, 'utf8'))
  settings.projects[0].defaultAgent = 'agy'
  writeFileSync(file, JSON.stringify(settings), 'utf8')
}

function writeConversation(sandbox: Sandbox): void {
  const at = Date.now() + 1000
  appendFileSync(join(sandbox.agyHome, 'history.jsonl'), line({ display: 'Add a retry to the sender', timestamp: at, workspace: sandbox.projectFolder, conversationId: CONVERSATION }))
  const logs = join(sandbox.agyHome, 'brain', CONVERSATION, '.system_generated', 'logs')
  mkdirSync(logs, { recursive: true })
  const stamp = new Date(at).toISOString()
  writeFileSync(join(logs, 'transcript.jsonl'), [
    { step_index: 0, source: 'USER_EXPLICIT', type: 'USER_INPUT', status: 'DONE', created_at: stamp, content: '<USER_REQUEST>\nAdd a retry to the sender\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nlocal time\n</ADDITIONAL_METADATA>' },
    { step_index: 1, source: 'MODEL', type: 'PLANNER_RESPONSE', status: 'DONE', created_at: stamp, model: 'gemini-4-hydrogen-high', content: 'I will add a `RetryPolicy` to the sender.', tool_calls: [{ name: 'run_command', args: { CommandLine: '"npm test"', toolSummary: '"Run the tests"' } }] },
    { step_index: 2, source: 'MODEL', type: 'GENERIC', status: 'DONE', created_at: stamp, content: 'Created At: now\nCompleted At: now\nTests  24 passed (24)' },
    { step_index: 3, source: 'MODEL', type: 'PLANNER_RESPONSE', status: 'DONE', created_at: stamp, model: 'gemini-4-hydrogen-high', content: 'All tests pass.' }
  ].map(line).join(''))
}

async function startAgy(page: Page): Promise<Locator> {
  await page.getByRole('button', { name: 'New Antigravity session in Smoke', exact: true }).click()
  await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
  return page.locator('.pane').first()
}

const switchTo = (pane: Locator, name: 'Chat' | 'Terminal'): Promise<void> => pane.getByRole('group', { name: 'Session view' }).getByRole('button', { name, exact: true }).click()

test('an Antigravity session starts, shows its transcript in chat and takes a typed message', async () => {
  const sandbox = createSandbox()
  useAgyDefault(sandbox)
  const { app, page } = await launchApp(sandbox, agyEnv())
  try {
    const pane = await startAgy(page)
    const termId = await activeTermId(page)
    await expect.poll(() => bufferText(page, termId)).toContain('READY agy')
    writeConversation(sandbox)
    await switchTo(pane, 'Chat')
    const chat = pane.locator('.chat')
    await expect(chat.locator('.chat-you')).toContainText('Add a retry to the sender', { timeout: 20_000 })
    await expect(chat.locator('.chat-you')).not.toContainText('USER_REQUEST')
    await expect(chat.locator('.chat-say code')).toHaveText('RetryPolicy')
    await expect(chat.locator('.chat-tool').first()).toContainText('Run the tests')
    const box = chat.getByRole('textbox', { name: 'Message' })
    await expect(box).toHaveAttribute('placeholder', /^Message Antigravity/)
    await box.fill('cap the backoff')
    await box.press('Enter')
    await expect.poll(() => bufferText(page, termId), { timeout: 15_000 }).toContain('GOT "cap the backoff"')
    await expect(chat.locator('.chat-you').last()).toContainText('cap the backoff', { timeout: 15_000 })
    await expect(chat.locator('.chat-say').last()).toHaveText('Done.', { timeout: 15_000 })
  } finally {
    await closeApp(app)
  }
})

test('the new-session menu offers Antigravity after Claude and Codex', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, agyEnv())
  try {
    await page.locator('#new-session-agent').click()
    const menu = page.getByRole('menu', { name: 'Choose agent' })
    await expect(menu.getByRole('menuitem', { name: 'Antigravity session' })).toBeVisible({ timeout: 10_000 })
    await expect(menu.locator('[data-agent]')).toHaveCount(3)
  } finally {
    await closeApp(app)
  }
})
