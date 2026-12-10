import { mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

const AGENT = resolve(__dirname, '../support/chatAgent.cjs')
const SESSION = '6c2d3e4f-5061-4a72-8c83-a4b5c6d7e8f9'
const CODEX_ID = '019bbbbb-0000-7000-8000-0000000000bb'
const REPLY = 'Here is the flow.\n\n```mermaid\nflowchart TD\n  A[Start] --> B{Ready}\n  B --> C[Done]\n```\n\nAnd a plain block:\n\n```ts\nconst a = 1\n```'
const line = (record: unknown): string => JSON.stringify(record) + '\n'

function agentEnv(sandbox: Sandbox): Record<string, string> {
  const node = process.execPath
  return {
    DAWSHA_CLAUDE_COMMAND: node,
    DAWSHA_CLAUDE_ARGS: JSON.stringify([AGENT, 'claude']),
    DAWSHA_CODEX_COMMAND: node,
    DAWSHA_CODEX_ARGS: JSON.stringify([AGENT, 'codex']),
    CHAT_LOG: join(sandbox.userData, 'unused.jsonl')
  }
}

async function expectDrawn(chat: Locator): Promise<void> {
  const diagram = chat.locator('.chat-diagram')
  await expect(diagram).toHaveCount(1, { timeout: 15_000 })
  await expect(diagram.locator('img.chat-diagram-img')).toBeVisible({ timeout: 30_000 })
  const src = await diagram.locator('img.chat-diagram-img').getAttribute('src')
  const svg = decodeURIComponent((src ?? '').replace('data:image/svg+xml;charset=utf-8,', ''))
  expect(svg).toMatch(/<svg[\s>]/)
  expect(svg).toContain('Start')
  expect(chat.locator('.chat-code', { hasText: 'const a = 1' })).toHaveCount(1)
  await diagram.getByRole('button', { name: 'Source' }).click({ force: true })
  await expect(diagram.locator('.chat-code')).toContainText('flowchart TD')
  await diagram.getByRole('button', { name: 'Diagram' }).click({ force: true })
  await diagram.locator('.chat-diagram-stage').click()
  await expect(chat.page().locator('.chat-lightbox img')).toBeVisible()
  await chat.page().keyboard.press('Escape')
  await expect(chat.page().locator('.chat-lightbox')).toHaveCount(0)
}

async function openChat(page: Page): Promise<Locator> {
  const pane = page.locator('.pane').first()
  await expect(pane).toBeVisible({ timeout: 20_000 })
  await pane.getByRole('group', { name: 'Session view' }).getByRole('button', { name: 'Chat', exact: true }).click()
  return pane.locator('.chat')
}

test('a Claude reply with a mermaid block is drawn in the Chat panel', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, agentEnv(sandbox))
  try {
    const log = join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'), `${SESSION}.jsonl`)
    mkdirSync(join(log, '..'), { recursive: true })
    writeFileSync(log, [
      { type: 'user', uuid: 'u1', timestamp: '2026-10-13T14:27:56.000Z', message: { role: 'user', content: 'draw me a diagram' } },
      { type: 'assistant', uuid: 'a1', message: { role: 'assistant', content: [{ type: 'text', text: REPLY }] } }
    ].map(line).join(''))
    await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
    await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
    const now = Date.now()
    writeFileSync(join(sandbox.sessionsDir, `${SESSION}.json`), JSON.stringify({ pid: process.pid, sessionId: SESSION, cwd: sandbox.projectFolder, name: 'Diagram', nameSource: 'user', status: 'idle', startedAt: now + 1000, updatedAt: now + 1000 }), 'utf8')
    await expectDrawn(await openChat(page))
  } finally {
    await closeApp(app)
  }
})

test('a Codex reply with a mermaid block is drawn in the Chat panel', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, agentEnv(sandbox))
  try {
    await page.keyboard.press('Control+Shift+N')
    await page.locator('.quickpick .option.selected .option-agent').filter({ hasText: /Codex$/ }).waitFor()
    await page.keyboard.type('smo')
    await page.keyboard.press('Enter')
    await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
    const dir = join(sandbox.codexHome, 'sessions', '2026', '10', '08')
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, `rollout-2026-10-08T12-00-00-${CODEX_ID}.jsonl`), [
      { type: 'session_meta', payload: { id: CODEX_ID, cwd: sandbox.projectFolder, timestamp: new Date(Date.now() + 1000).toISOString() } },
      { type: 'event_msg', payload: { type: 'item_completed', item: { type: 'UserMessage', id: 'u1', content: [{ type: 'text', text: 'draw me a diagram' }] } } },
      { type: 'event_msg', payload: { type: 'item_completed', item: { type: 'AgentMessage', id: 'a1', content: [{ type: 'Text', text: REPLY }], phase: 'final_answer' } } }
    ].map(line).join(''))
    writeFileSync(join(sandbox.codexHome, 'session_index.jsonl'), JSON.stringify({ id: CODEX_ID, thread_name: 'Diagram', updated_at: new Date().toISOString() }) + '\n')
    await expect(page.locator('.pane-title', { hasText: 'Diagram' })).toHaveCount(1, { timeout: 20_000 })
    await expectDrawn(await openChat(page))
  } finally {
    await closeApp(app)
  }
})
