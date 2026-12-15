import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { execFileSync } from 'node:child_process'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const git = (cwd: string, ...args: string[]): void => {
  execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.invalid', ...args], { cwd })
}

test('probe: Monaco mounts under the CSP', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox({ settings: { filesEditor: 'monaco' } })
  const repo = sandbox.projectFolder
  mkdirSync(join(repo, 'src'), { recursive: true })
  git(repo, 'init', '-q', '-b', 'main')
  writeFileSync(join(repo, 'src', 'a.ts'), 'export const one = 1\nexport function run() {\n  return one\n}\n')
  writeFileSync(join(repo, 'src', 'b.cs'), 'namespace X { public class Foo { public int Bar() { return 1; } } }\n')
  git(repo, 'add', '.')
  git(repo, 'commit', '-q', '-m', 'first')
  const { app, page } = await launchApp(sandbox)
  const problems: string[] = []
  page.on('console', (message) => { if ((message.type() === 'error' || message.type() === 'warning') && !message.text().includes('status of 404')) problems.push(`${message.type()}: ${message.text()}`) })
  page.on('response', (response) => { if (response.status() >= 400 && !response.url().startsWith('dawsha-image:')) problems.push('HTTP ' + response.status() + ' ' + response.url()) })
  page.on('pageerror', (error) => problems.push(`pageerror: ${error.message}`))
  try {
    await page.locator('#files-button').click()
    await expect(page.locator('#files-view')).toBeVisible()
    expect(await page.evaluate(() => document.querySelectorAll('.monaco-editor').length)).toBe(0)
    await page.locator('.files-row[data-path="src"]').click()
    await page.locator('.files-row[data-path="src/a.ts"]').click()
    await expect(page.locator('.monaco-editor')).toBeVisible({ timeout: 30_000 })
    await expect(page.locator('.monaco-editor .view-lines')).toContainText('export function run')
    await page.waitForTimeout(1500)
    console.log('workers', page.workers().map((worker) => worker.url()))
    console.log(JSON.stringify(problems))
    expect(problems).toEqual([])
  } finally {
    await closeApp(app)
  }
})
