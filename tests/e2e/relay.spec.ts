import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

const AGENT = resolve(__dirname, '../support/chatAgent.cjs')
const CLAUDE_ID = '7a1c2d3e-4f50-4a61-8b72-93a4b5c6d7e8'
const CODEX_ID = '0198aaaa-bbbb-7ccc-8ddd-eeeeffff0001'
const line = (record: unknown): string => JSON.stringify(record) + '\n'

const claudeLog = (sandbox: Sandbox): string => join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'), `${CLAUDE_ID}.jsonl`)
const codexLog = (sandbox: Sandbox): string => join(sandbox.codexHome, 'sessions', '2026', '10', '08', `rollout-2026-10-08T12-00-00-${CODEX_ID}.jsonl`)

function agentEnv(sandbox: Sandbox): Record<string, string> {
  const node = process.execPath
  return {
    CHAT_LOG_CLAUDE: claudeLog(sandbox),
    CHAT_LOG_CODEX: codexLog(sandbox),
    CHAT_LOG_PROMPT: '1',
    DAWSHA_CLAUDE_COMMAND: node,
    DAWSHA_CLAUDE_ARGS: JSON.stringify([AGENT, 'claude']),
    DAWSHA_CODEX_COMMAND: node,
    DAWSHA_CODEX_ARGS: JSON.stringify([AGENT, 'codex'])
  }
}

function claudeSession(sandbox: Sandbox, status: 'busy' | 'idle'): void {
  const now = Date.now()
  writeFileSync(join(sandbox.sessionsDir, `${CLAUDE_ID}.json`), JSON.stringify({ pid: process.pid, sessionId: CLAUDE_ID, cwd: sandbox.projectFolder, name: 'Relay', nameSource: 'user', status, startedAt: now + 1000, updatedAt: now + 1000 }), 'utf8')
}

function codexSession(sandbox: Sandbox): void {
  mkdirSync(join(codexLog(sandbox), '..'), { recursive: true })
  writeFileSync(codexLog(sandbox), line({ type: 'session_meta', payload: { id: CODEX_ID, cwd: sandbox.projectFolder, timestamp: new Date(Date.now() + 1000).toISOString() } }))
  writeFileSync(join(sandbox.codexHome, 'session_index.jsonl'), line({ id: CODEX_ID, thread_name: 'Relay', updated_at: new Date().toISOString() }))
}

function claudeSays(sandbox: Sandbox, user: string, reply: string): void {
  mkdirSync(join(claudeLog(sandbox), '..'), { recursive: true })
  appendFileSync(claudeLog(sandbox), line({ type: 'user', uuid: `u-${user}`, timestamp: new Date().toISOString(), message: { role: 'user', content: user } }) + line({ type: 'assistant', uuid: `a-${user}`, message: { role: 'assistant', content: [{ type: 'text', text: reply }] } }))
}

async function startRelay(page: Page, sandbox: Sandbox): Promise<Locator> {
  await page.locator('#new-session-agent').click()
  await page.getByRole('menuitem', { name: /Relay chat/ }).click()
  const dialog = page.getByRole('dialog', { name: 'New relay chat' })
  await expect(dialog).toBeVisible()
  await dialog.getByLabel('First message').fill('Build the parser')
  claudeSession(sandbox, 'idle')
  await dialog.getByRole('button', { name: 'Start relay' }).click()
  await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
  claudeSay(sandbox)
  return page.locator('.pane').first()
}

const claudeSay = (sandbox: Sandbox): void => claudeSays(sandbox, 'Build the parser', 'The parser is built.')

async function switchTo(page: Page, pane: Locator, name: string): Promise<void> {
  await pane.locator('.relay-chip').click()
  await page.locator(`.relay-menu .relay-item[data-agent="${name}"]`).click()
}

test('a relay switches agents, keeps one thread, and brings an agent back with a catch-up', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, agentEnv(sandbox))
  try {
    const pane = await startRelay(page, sandbox)
    const chat = pane.locator('.chat')
    await expect(chat).toBeVisible()
    await expect(pane.locator('.relay-chip')).toContainText('Claude')
    await expect(chat.locator('.chat-you').first()).toContainText('Build the parser', { timeout: 20_000 })
    await expect(chat.locator('.chat-who').first()).toContainText('Claude')

    codexSession(sandbox)
    await switchTo(page, pane, 'codex')
    await expect(pane.locator('.relay-chip')).toContainText('Codex')
    await expect(chat.locator('.chat-switch').first()).toContainText('Switched to Codex', { timeout: 20_000 })
    await expect(chat.locator('.chat-thread')).not.toContainText('[Dawsha relay]')
    await expect(page.locator('.sess-row .relay-marks').first()).toBeVisible()

    await expect.poll(() => readFileSync(codexLog(sandbox), 'utf8').endsWith('\n') && readFileSync(codexLog(sandbox), 'utf8').includes('AgentMessage')).toBe(true)
    await chat.getByLabel('Message').fill('Now add tests')
    await chat.getByLabel('Message').press('Enter')
    await expect(chat.locator('.chat-say').filter({ hasText: 'Echo: Now add tests' })).toBeVisible({ timeout: 20_000 })

    appendFileSync(codexLog(sandbox), line({ type: 'event_msg', payload: { type: 'task_complete', last_agent_message: 'Echo' } }))
    await expect(pane.locator('.pane-state')).not.toContainText(/working/i, { timeout: 20_000 })
    await switchTo(page, pane, 'claude')
    await expect(pane.locator('.relay-chip')).toContainText('Claude')
    await expect(chat.locator('.chat-switch').filter({ hasText: 'Switched back to Claude' })).toBeVisible({ timeout: 20_000 })
    await expect(chat.locator('.chat-switch').filter({ hasText: 'Switched back to Claude' })).toContainText('caught up on 1 turn')
    await page.keyboard.press('Control+Shift+R')
    await expect(page.locator('.resume-picker')).toBeVisible()
    await expect(page.locator('.rp-row')).toHaveCount(1, { timeout: 20_000 })
    await expect(page.locator('.rp-row')).toContainText('Build the parser')
  } finally {
    await closeApp(app)
  }
})

test('a switch while the agent is working asks first, and an inactive agent terminal is read-only', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, agentEnv(sandbox))
  try {
    const pane = await startRelay(page, sandbox)
    await expect(pane.locator('.chat .chat-you').first()).toContainText('Build the parser', { timeout: 20_000 })
    codexSession(sandbox)
    claudeSession(sandbox, 'busy')
    await expect(pane.locator('.pane-state')).toContainText(/working/i, { timeout: 20_000 })
    await switchTo(page, pane, 'codex')
    await expect(page.getByRole('alertdialog')).toBeVisible()
    const dialog = page.getByRole('alertdialog')
    await expect(dialog.getByRole('button', { name: /Stop .* and switch/ })).toBeVisible()
    await expect(dialog.getByRole('button', { name: /when .* finishes/ })).toBeVisible()
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(pane.locator('.relay-chip')).toContainText('Claude')

    claudeSession(sandbox, 'idle')
    await expect(pane.locator('.pane-state')).not.toContainText(/working/i, { timeout: 20_000 })
    await switchTo(page, pane, 'codex')
    await expect(pane.locator('.relay-chip')).toContainText('Codex')
    await pane.getByRole('group', { name: 'Session view' }).getByRole('button', { name: 'Terminal', exact: true }).click()
    await pane.getByRole('tab', { name: /Claude/ }).click()
    await expect(pane.locator('.relay-readonly')).toContainText('read-only')
    await pane.locator('.relay-readonly').getByRole('button', { name: 'Make active' }).click()
    await expect(pane.locator('.relay-chip')).toContainText('Claude')
    await expect(pane.locator('.relay-readonly')).toBeHidden()
  } finally {
    await closeApp(app)
  }
})

const AGY = resolve(__dirname, '../support/fakeAgy.cjs')
const AGY_ID = '7c1d2e3f-4a50-4b61-9c72-83a4b5c6d7e8'
const agyTranscript = (sandbox: Sandbox): string => join(sandbox.agyHome, 'brain', AGY_ID, '.system_generated', 'logs', 'transcript.jsonl')

test('a relay hands the chat to Antigravity and back, and its menus list every other agent', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, { ...agentEnv(sandbox), DAWSHA_AGY_COMMAND: process.execPath, DAWSHA_AGY_ARGS: JSON.stringify([AGY]), FAKE_AGY_ID: AGY_ID })
  try {
    const pane = await startRelay(page, sandbox)
    const chat = pane.locator('.chat')
    await expect(chat.locator('.chat-you').first()).toContainText('Build the parser', { timeout: 20_000 })

    await switchTo(page, pane, 'agy')
    await expect(pane.locator('.relay-chip')).toContainText('Antigravity')
    await expect(chat.locator('.chat-switch').first()).toContainText('Switched to Antigravity', { timeout: 20_000 })
    await expect(chat.locator('.chat-thread')).not.toContainText('[Dawsha relay]')
    await expect.poll(() => existsSync(agyTranscript(sandbox)) && readFileSync(agyTranscript(sandbox), 'utf8').includes('Echo:'), { timeout: 20_000 }).toBe(true)

    await chat.getByLabel('Message').fill('Now add tests')
    await chat.getByLabel('Message').press('Enter')
    await expect(chat.locator('.chat-say').filter({ hasText: 'Echo: Now add tests' })).toBeVisible({ timeout: 20_000 })
    await expect(chat.locator('.chat-say').filter({ hasText: 'Done.' }).last()).toBeVisible({ timeout: 20_000 })
    await expect(pane.locator('.pane-state')).not.toContainText(/working/i, { timeout: 20_000 })

    await pane.locator('.relay-chip').click()
    await expect(page.locator('.relay-menu .relay-item')).toHaveCount(3)
    await page.keyboard.press('Escape')
    await pane.locator('.pane-actions-button, [aria-label="Pane actions"]').first().click()
    await page.getByRole('menuitem', { name: 'New terminal' }).click()
    await expect(page.getByRole('menuitem', { name: /Antigravity/ })).toHaveCount(0)
    await expect(page.getByRole('menuitem', { name: /Claude/ })).toHaveCount(0)
    await expect(page.getByRole('menuitem', { name: /Codex/ })).toHaveCount(1)
    await page.keyboard.press('Escape')

    await switchTo(page, pane, 'claude')
    await expect(pane.locator('.relay-chip')).toContainText('Claude')
    await expect(chat.locator('.chat-switch').filter({ hasText: 'Switched back to Claude' })).toBeVisible({ timeout: 20_000 })
  } finally {
    await closeApp(app)
  }
})

test('the Mini window shows a relay chat with its mark and switches its agent', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, agentEnv(sandbox))
  try {
    const pane = await startRelay(page, sandbox)
    await expect(pane.locator('.relay-chip')).toContainText('Claude')
    const opened = app.waitForEvent('window')
    await page.getByRole('button', { name: 'View', exact: true }).click()
    await page.getByRole('menuitem', { name: 'Mini window' }).click()
    const mini = await opened
    const card = mini.locator('.mini-card')
    await expect(card.locator('.mini-relay-mark')).toBeVisible()
    await expect(card.locator('.mini-chip-relay')).toContainText('Relay · Claude')
    codexSession(sandbox)
    await card.getByRole('button', { name: 'Switch agent to Codex' }).click()
    await expect(pane.locator('.relay-chip')).toContainText('Codex', { timeout: 20_000 })
    await expect(card.locator('.mini-chip-relay')).toContainText('Relay · Codex')
    await expect(card.locator('.agent-mark')).toHaveClass(/codex/)
  } finally {
    await closeApp(app)
  }
})
