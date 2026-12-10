import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from '../e2e/helpers'
import { resize, settle } from './harness'

// Chat panel shots with a rendered Mermaid flowchart, dark and light. Output folder: docs/screenshots.
const OUT = resolve(__dirname, '../../docs/screenshots')
const AGENT = resolve(__dirname, '../support/chatAgent.cjs')
const SESSION = '7d3e4f50-6172-4b83-9d94-b5c6d7e8f9a0'
const REPLY = [
  'Here is the order flow. Stock is checked before anything ships.',
  '',
  '```mermaid',
  'flowchart TD',
  '  A[Receive order] --> B[Check stock]',
  '  B --> C{In stock?}',
  '  C -->|Yes| D[Reserve items]',
  '  D --> E[Pack and ship]',
  '  C -->|No| F[Queue restock]',
  '  F --> B',
  '```'
].join('\n')
const THEMES = [
  ['dark', undefined],
  ['light', 'dawsha-daylight']
] as const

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

function seedTheme(sandbox: Sandbox, themeId: string | undefined): void {
  const path = join(sandbox.userData, 'settings.json')
  const settings = JSON.parse(readFileSync(path, 'utf8'))
  writeFileSync(path, JSON.stringify({ ...settings, ...(themeId ? { theme: { id: themeId } } : {}) }), 'utf8')
}

async function openChat(page: Page): Promise<Locator> {
  const pane = page.locator('.pane').first()
  await expect(pane).toBeVisible({ timeout: 20_000 })
  await pane.getByRole('group', { name: 'Session view' }).getByRole('button', { name: 'Chat', exact: true }).click()
  return pane.locator('.chat')
}

for (const [mode, themeId] of THEMES) {
  test(`${mode}: Chat panel shows the rendered Mermaid flowchart`, async () => {
    test.setTimeout(180_000)
    const sandbox = createSandbox()
    seedTheme(sandbox, themeId)
    const { app, page } = await launchApp(sandbox, agentEnv(sandbox))
    try {
      await resize(app)
      const log = join(sandbox.claudeHome, 'projects', sandbox.projectFolder.replace(/[^A-Za-z0-9]/g, '-'), `${SESSION}.jsonl`)
      mkdirSync(join(log, '..'), { recursive: true })
      writeFileSync(
        log,
        [
          { type: 'user', uuid: 'u1', timestamp: '2026-12-10T09:00:00.000Z', message: { role: 'user', content: 'Draw the order flow with the stock check' } },
          { type: 'assistant', uuid: 'a1', message: { role: 'assistant', content: [{ type: 'text', text: REPLY }] } }
        ]
          .map(line)
          .join('')
      )
      await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
      await expect(page.locator('.pane')).toHaveCount(1, { timeout: 20_000 })
      const now = Date.now()
      writeFileSync(
        join(sandbox.sessionsDir, `${SESSION}.json`),
        JSON.stringify({ pid: process.pid, sessionId: SESSION, cwd: sandbox.projectFolder, name: 'Order flow', nameSource: 'user', status: 'idle', startedAt: now + 1000, updatedAt: now + 1000 }),
        'utf8'
      )
      const chat = await openChat(page)
      const image = chat.locator('.chat-diagram img.chat-diagram-img')
      await expect(image).toBeVisible({ timeout: 30_000 })
      await image.scrollIntoViewIfNeeded()
      await settle(page, 1200)
      await expect(image).toBeVisible()
      mkdirSync(OUT, { recursive: true })
      await page.locator('.pane').first().screenshot({ path: join(OUT, `chat-diagram-${mode}.png`) })
    } finally {
      await closeApp(app)
    }
  })
}
