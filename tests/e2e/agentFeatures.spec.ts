import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp, openSettings } from './helpers'

test('Settings > Claude Code features switches the env keys and keeps the rest of settings.json', async () => {
  const sandbox = createSandbox()
  mkdirSync(join(sandbox.claudeHome, '.claude'), { recursive: true })
  const file = join(sandbox.claudeHome, '.claude', 'settings.json')
  writeFileSync(file, JSON.stringify({ model: 'opus', env: { KEEP: 'me' } }))
  const { app, page } = await launchApp(sandbox)
  try {
    await openSettings(page, 'features')
    await expect(page.getByText('Switches for Claude Code that its settings file does not document')).toHaveCount(1)
    const todo = page.locator('.set-row[data-feature="todo-tools"]')
    await expect(todo).toContainText('CLAUDE_CODE_ENABLE_TODO_TOOLS')
    await expect(todo.getByRole('switch')).toHaveAttribute('aria-checked', 'false')
    await todo.getByRole('switch').click()
    await expect(todo.getByRole('switch')).toHaveAttribute('aria-checked', 'true')
    expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual({ model: 'opus', env: { KEEP: 'me', CLAUDE_CODE_ENABLE_TODO_TOOLS: '1' } })
    await todo.getByRole('switch').click()
    await expect(todo.getByRole('switch')).toHaveAttribute('aria-checked', 'false')
    expect(JSON.parse(readFileSync(file, 'utf8'))).toEqual({ model: 'opus', env: { KEEP: 'me' } })
  } finally {
    await closeApp(app)
  }
})

test('Settings > Claude Code features refuses to write a settings.json that is not valid JSON', async () => {
  const sandbox = createSandbox()
  mkdirSync(join(sandbox.claudeHome, '.claude'), { recursive: true })
  const file = join(sandbox.claudeHome, '.claude', 'settings.json')
  writeFileSync(file, '{ "model": ')
  const { app, page } = await launchApp(sandbox)
  try {
    await openSettings(page, 'features')
    await expect(page.locator('#features-error')).toContainText('not valid JSON')
    expect(readFileSync(file, 'utf8')).toBe('{ "model": ')
  } finally {
    await closeApp(app)
  }
})
