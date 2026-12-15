import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'
import { editorOf } from './support/editorPage'

function put(root: string, rel: string, text: string): void {
  const full = join(root, ...rel.split('/'))
  mkdirSync(join(full, '..'), { recursive: true })
  writeFileSync(full, text)
}

const BAD = "export const n: number = 'text'\n"
const STRINGS = "const s = 'abc'\ns.toU\nexport { s }\n"
const UNUSED = 'export function f(): number {\n  const unused = 1\n  return 2\n}\n'
const RENAME = 'export const value = 1\nexport const next = value + 1\nexport const again = value * 2\n'

function makeProject(sandbox: Sandbox): void {
  const root = sandbox.projectFolder
  put(root, 'tsconfig.json', JSON.stringify({ compilerOptions: { target: 'es2020', module: 'esnext', strict: true, noEmit: true, noUnusedLocals: true }, include: ['src'] }))
  put(root, 'src/bad.ts', BAD)
  put(root, 'src/strings.ts', STRINGS)
  put(root, 'src/unused.ts', UNUSED)
  put(root, 'src/rename.ts', RENAME)
}

interface Probe { folder: string }

async function open(page: Page, probe: Probe, path: string, text: string): Promise<void> {
  await page.evaluate(() => {
    const w = window as unknown as { __lspDiagnostics?: Record<string, unknown[]>; gridApi: { lsp: { onDiagnostics(cb: (e: { path: string; diagnostics: unknown[] }) => void): () => void } } }
    if (w.__lspDiagnostics) return
    w.__lspDiagnostics = {}
    w.gridApi.lsp.onDiagnostics((event) => { (w.__lspDiagnostics as Record<string, unknown[]>)[event.path] = event.diagnostics })
  })
  await page.evaluate(({ folder, path, text }) => (window as unknown as { gridApi: { lsp: { open(r: unknown): Promise<unknown> } } }).gridApi.lsp.open({ folder, path, version: 1, text }), { folder: probe.folder, path, text })
}

async function ask(page: Page, probe: Probe, path: string, method: string, params: unknown): Promise<unknown> {
  return page.evaluate(async ({ folder, path, method, params }) => {
    const reply = await (window as unknown as { gridApi: { lsp: { request(r: unknown): Promise<{ ok: boolean; result?: unknown }> } } }).gridApi.lsp.request({ folder, path, method, params, requestId: Math.floor(Math.random() * 1e9) })
    return reply.ok ? reply.result : null
  }, { folder: probe.folder, path, method, params })
}

test('the language host answers completion, hover, a code action and rename, and fills the Problems panel', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  makeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  const probe: Probe = { folder: sandbox.projectFolder }
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await page.locator('#files-ptab-problems').click()
    await expect(page.locator('#lsp-problems-empty')).toBeVisible()

    await open(page, probe, 'src/strings.ts', STRINGS)
    await expect.poll(async () => JSON.stringify(await ask(page, probe, 'src/strings.ts', 'textDocument/completion', { position: { line: 1, character: 5 }, context: { triggerKind: 1 } })), { timeout: 90_000 }).toContain('toUpperCase')
    await expect.poll(async () => JSON.stringify(await ask(page, probe, 'src/strings.ts', 'textDocument/hover', { position: { line: 0, character: 6 } })), { timeout: 30_000 }).toContain('const s')

    await open(page, probe, 'src/rename.ts', RENAME)
    await expect.poll(async () => JSON.stringify(await ask(page, probe, 'src/rename.ts', 'textDocument/prepareRename', { position: { line: 0, character: 14 } })), { timeout: 30_000 }).toContain('"character":13')
    const edit = await ask(page, probe, 'src/rename.ts', 'textDocument/rename', { position: { line: 0, character: 14 }, newName: 'total' }) as { changes?: Record<string, unknown[]>; documentChanges?: Array<{ edits: unknown[] }> }
    const edits = Object.values(edit.changes ?? {}).flat().length + (edit.documentChanges ?? []).reduce((sum, change) => sum + change.edits.length, 0)
    expect(edits).toBe(3)

    await open(page, probe, 'src/unused.ts', UNUSED)
    await expect.poll(() => page.evaluate(() => ((window as unknown as { __lspDiagnostics: Record<string, unknown[]> }).__lspDiagnostics['src/unused.ts'] ?? []).length), { timeout: 60_000 }).toBeGreaterThan(0)
    const diagnostics = await page.evaluate(() => (window as unknown as { __lspDiagnostics: Record<string, unknown[]> }).__lspDiagnostics['src/unused.ts'])
    const actions = await ask(page, probe, 'src/unused.ts', 'textDocument/codeAction', { range: { start: { line: 1, character: 8 }, end: { line: 1, character: 14 } }, context: { diagnostics } })
    expect(JSON.stringify(actions)).toMatch(/unused/i)

    await open(page, probe, 'src/bad.ts', BAD)
    const row = page.locator('#lsp-problems .lsp-row-problem[data-path="src/bad.ts"]')
    await expect(row).toBeVisible({ timeout: 60_000 })
    await expect(row).toContainText('not assignable')
    await expect(page.locator('#lsp-problems-summary')).toContainText('error')
    await row.locator('.lsp-problem-open').click()
    await expect(page.locator('.files-tab.active')).toContainText('bad.ts')
    await expect(page.locator('#files-status-pos')).toContainText('Ln 1')

    await page.locator('#lsp-problems .lsp-filter[data-filter="warning"]').click()
    await expect(row).toBeHidden()
  } finally {
    await closeApp(app)
  }
})

test('the completion list opens in the editor with a name on every item once the server is ready', async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  makeProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await page.locator('#files-button').click()
    await page.locator('.files-row[data-path="src"]').click()
    await page.locator('.files-row[data-path="src/strings.ts"]').click()
    const editor = editorOf(page)
    await expect(editor.content).toContainText('abc')
    await editor.content.click()
    await page.keyboard.press('Control+End')
    await page.keyboard.type('s.')
    const list = page.locator('.suggest-widget.visible')
    for (let attempt = 0; attempt < 40 && !(await list.isVisible()); attempt += 1) {
      await page.keyboard.press('Control+Space')
      await page.waitForTimeout(2000)
    }
    await expect(list).toBeVisible()
    const first = list.locator('.monaco-list-row').first()
    await expect(first).toBeVisible()
    await expect.poll(async () => ((await first.locator('.label-name').first().textContent()) ?? '').trim().length, { timeout: 30_000 }).toBeGreaterThan(0)
    const sits = await first.evaluate((row) => {
      const label = row.querySelector('.label-name')!.getBoundingClientRect()
      const box = row.getBoundingClientRect()
      return label.width > 0 && label.top >= box.top - 1 && label.bottom <= box.bottom + 1
    })
    expect(sits).toBe(true)
    await expect(list.locator('.monaco-list-row .label-name').filter({ hasText: /^toUpperCase$|^toLowerCase$|^charAt$/ }).first()).toBeVisible()
  } finally {
    await closeApp(app)
  }
})

test("a project's own TypeScript runs only after a confirm that names its path, and a file in the repository cannot switch it on", async () => {
  test.setTimeout(240_000)
  const sandbox = createSandbox()
  makeProject(sandbox)
  put(sandbox.projectFolder, 'node_modules/typescript/lib/tsserver.js', 'throw new Error("must not run")\n')
  put(sandbox.projectFolder, '.dawsha/lsp.json', JSON.stringify({ typescript: 'workspace' }))
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1440, height: 880 })
    await page.locator('#files-button').click()
    await page.locator('.files-row[data-path="src"]').click()
    await page.locator('.files-row[data-path="src/strings.ts"]').click()
    const notice = page.locator('#lsp-workspace-notice')
    await expect(notice).toBeVisible({ timeout: 60_000 })
    await expect(notice).toContainText('tsserver.js')
    await page.locator('#lsp-workspace-approve').click()
    const dialog = page.locator('.dialog[role="alertdialog"]')
    await expect(dialog).toContainText('tsserver.js')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('#lsp-workspace-approve')).toBeVisible()
    const status = await page.evaluate((folder) => (window as unknown as { gridApi: { lsp: { workspaceTypescript(f: string, a: string): Promise<{ approved: boolean }> } } }).gridApi.lsp.workspaceTypescript(folder, 'status'), sandbox.projectFolder)
    expect(status.approved).toBe(false)
  } finally {
    await closeApp(app)
  }
})
