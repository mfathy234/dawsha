import { chmodSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'
import { editorOf } from './support/editorPage'

const readSettings = (dir: string): any => JSON.parse(readFileSync(join(dir, 'settings.json'), 'utf8'))
const row = (page: Page, path: string) => page.locator(`.files-row[data-path="${path}"]`)

async function openFiles(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1440, height: 880 })
  await page.locator('#files-button').click()
  await expect(page.locator('#files-view')).toBeVisible()
}

test('Files has no page header, a rail that switches the left column, and splitters that keep their width', async () => {
  const sandbox = createSandbox()
  writeFileSync(join(sandbox.projectFolder, 'a.txt'), 'alpha\n')
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await expect(page.locator('#files-view .page-header')).toHaveCount(0)
    for (const id of ['files', 'search', 'review', 'debug', 'tests', 'history', 'profiler']) await expect(page.locator(`#files-rail-${id}`)).toBeVisible()
    await expect(page.locator('#files-rail-files')).toHaveAttribute('aria-pressed', 'true')

    await page.locator('#files-rail-search').click()
    await expect(page.locator('#files-rail-search')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('#files-rail-files')).toHaveAttribute('aria-pressed', 'false')
    await page.locator('#files-rail-review').click()
    await expect(page.locator('#files-rail-review')).toHaveAttribute('aria-pressed', 'true')
    await page.locator('#files-rail-files').click()
    await expect(row(page, 'a.txt')).toBeVisible()
    await page.locator('#files-rail-files').click()
    await expect(page.locator('#files-view')).toHaveClass(/no-explorer/)
    await page.locator('#files-rail-files').click()
    await expect(page.locator('#files-view')).not.toHaveClass(/no-explorer/)

    const splitter = page.locator('.files-splitter-explorer')
    const widthOf = (): Promise<number> => page.locator('.files-tree-col').evaluate((node) => Math.round(node.getBoundingClientRect().width))
    const before = await widthOf()
    await splitter.focus()
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('ArrowRight')
    await expect.poll(widthOf).toBe(before + 32)
    await expect.poll(() => readSettings(sandbox.userData).filesLayout?.widths?.explorer).toBe(before + 32)

    const box = (await splitter.boundingBox())!
    await page.mouse.move(box.x + box.width / 2, box.y + 200)
    await page.mouse.down()
    await page.mouse.move(box.x + 60, box.y + 200, { steps: 5 })
    await page.mouse.up()
    await expect.poll(widthOf).toBeGreaterThan(before + 32 + 40)
    await splitter.dblclick()
    await expect.poll(widthOf).toBe(280)
  } finally {
    await closeApp(app)
  }
})

test('a file opens editable with no mode to switch on, and one the system marks read-only stays read-only', async () => {
  const sandbox = createSandbox()
  writeFileSync(join(sandbox.projectFolder, 'edit.txt'), 'one\n')
  writeFileSync(join(sandbox.projectFolder, 'locked.txt'), 'locked\n')
  chmodSync(join(sandbox.projectFolder, 'locked.txt'), 0o444)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'edit.txt').click()
    await expect(editorOf(page).content).toContainText('one')
    await expect(page.locator('#files-edit')).toHaveCount(0)
    await editorOf(page).focus()
    await page.keyboard.press('Control+End')
    await page.keyboard.type('two')
    await expect(page.locator('.files-tab.active')).toHaveClass(/dirty/)
    await page.keyboard.press('Control+s')
    await expect.poll(() => readFileSync(join(sandbox.projectFolder, 'edit.txt'), 'utf8')).toContain('two')

    await row(page, 'locked.txt').click()
    await expect(editorOf(page).content).toContainText('locked')
    await expect(page.locator('#files-status')).toContainText('Read only')
    await editorOf(page).focus()
    await page.keyboard.type('zzz')
    await expect(page.locator('.files-tab.active')).not.toHaveClass(/dirty/)
  } finally {
    chmodSync(join(sandbox.projectFolder, 'locked.txt'), 0o644)
    await closeApp(app)
  }
})

test('tabs reorder by dragging, the overflow menu lists every tab, and nothing closes by itself', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  mkdirSync(join(sandbox.projectFolder, 'src'))
  const names = Array.from({ length: 24 }, (_, index) => `module-number-${String(index).padStart(2, '0')}.txt`)
  for (const name of names) writeFileSync(join(sandbox.projectFolder, 'src', name), `${name}\n`)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'src').click()
    for (const name of names) await row(page, `src/${name}`).click({ modifiers: ['Control'] })
    await expect(page.locator('.files-tab')).toHaveCount(24)
    await expect(page.locator('#files-tabs-overflow')).toBeVisible()
    await page.locator('#files-tabs-overflow').click()
    await expect(page.locator('.ctx-menu .ctx-item')).toHaveCount(24)
    await page.locator('.ctx-menu .ctx-item', { hasText: 'module-number-02.txt' }).click()
    await expect(page.locator('.files-tab.active')).toContainText('module-number-02.txt')
    await expect(page.locator('.files-tab')).toHaveCount(24)

    const order = async (): Promise<string[]> => page.locator('.files-tab').evaluateAll((nodes) => nodes.map((node) => (node as HTMLElement).dataset.path ?? ''))
    const first = page.locator('.files-tab').nth(0)
    const third = page.locator('.files-tab').nth(2)
    await third.scrollIntoViewIfNeeded()
    await first.dragTo(third, { targetPosition: { x: 30, y: 10 } })
    const after = await order()
    expect(after[0]).toBe('src/module-number-01.txt')
    expect(after).toContain('src/module-number-00.txt')
    expect(after.indexOf('src/module-number-00.txt')).toBeGreaterThan(0)
  } finally {
    await closeApp(app)
  }
})

test('Open to the side shows a second editor group that edits and saves on its own', async () => {
  const sandbox = createSandbox()
  writeFileSync(join(sandbox.projectFolder, 'a.txt'), 'alpha\n')
  writeFileSync(join(sandbox.projectFolder, 'b.txt'), 'beta\n')
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'a.txt').click({ modifiers: ['Control'] })
    await row(page, 'b.txt').click({ modifiers: ['Control'] })
    await expect(page.locator('#files-group-side')).toBeHidden()
    await row(page, 'a.txt').click({ button: 'right' })
    await page.getByRole('menuitem', { name: /Open to the side/ }).click()
    await expect(page.locator('#files-group-side')).toBeVisible()
    await expect(page.locator('#files-group-tab .files-group-tab-name')).toContainText('a.txt')
    await expect(page.locator('.files-tab')).toHaveCount(1)
    await expect(page.locator('#files-group-side .lines-content > .view-lines')).toContainText('alpha')
    await expect(editorOf(page).content).toContainText('beta')

    await page.locator('#files-group-side .lines-content > .view-lines').click()
    await page.keyboard.press('Control+End')
    await page.keyboard.type('side edit')
    await page.keyboard.press('Control+s')
    await expect.poll(() => readFileSync(join(sandbox.projectFolder, 'a.txt'), 'utf8')).toContain('side edit')
    expect(readFileSync(join(sandbox.projectFolder, 'b.txt'), 'utf8')).toBe('beta\n')

    await page.keyboard.type(' more')
    await expect(page.locator('#files-group-tab')).toHaveClass(/dirty/)
    writeFileSync(join(sandbox.projectFolder, 'a.txt'), 'alpha\nchanged on disk\n')
    await expect(page.locator('#files-group-conflict')).toBeVisible({ timeout: 10_000 })
    await expect(page.locator('#files-conflict')).toBeHidden()
    await page.locator('#files-group-keep').click()
    await expect(page.locator('#files-group-conflict')).toBeHidden()
    await expect.poll(() => readFileSync(join(sandbox.projectFolder, 'a.txt'), 'utf8')).toContain('more')

    await page.locator('#files-group-swap').click()
    await expect(page.locator('#files-group-tab .files-group-tab-name')).toContainText('b.txt')
    await expect(page.locator('.files-tab.active')).toContainText('a.txt')
    await expect(page.locator('.files-stage > .files-editor:not([hidden]) .lines-content > .view-lines')).toContainText('alpha')
    await expect(page.locator('#files-group-side .files-editor:not([hidden]) .lines-content > .view-lines')).toContainText('beta')
    await page.locator('#files-group-swap').click()
    await expect(page.locator('.files-stage > .files-editor:not([hidden]) .lines-content > .view-lines')).toContainText('beta')
    await expect(page.locator('#files-group-side .files-editor:not([hidden]) .lines-content > .view-lines')).toContainText('alpha')
    await row(page, 'a.txt').click({ button: 'right' })
    await page.getByRole('menuitem', { name: /Open to the side/ }).click()
    await expect(page.locator('#files-group-tab .files-group-tab-name')).toContainText('a.txt')
    await expect(page.locator('.files-stage > .files-editor:not([hidden]) .lines-content > .view-lines')).toContainText('beta')
    await expect(page.locator('#files-group-side .files-editor:not([hidden]) .lines-content > .view-lines')).toContainText('alpha')
    await page.locator('#files-group-close').click()
    await expect(page.locator('#files-group-side')).toBeHidden()
  } finally {
    await closeApp(app)
  }
})

test('a file that is not UTF-8 asks how to read it, then opens and saves in that encoding', async () => {
  const sandbox = createSandbox()
  const bytes = Buffer.concat([Buffer.from('caf'), Buffer.from([0xe9]), Buffer.from('\n')])
  writeFileSync(join(sandbox.projectFolder, 'latin.txt'), bytes)
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'latin.txt').click()
    await expect(page.locator('#files-empty')).toContainText('isn\'t UTF-8')
    await page.locator('#files-encoding-choice').selectOption('windows-1252')
    await page.locator('#files-encoding-open').click()
    await expect(editorOf(page).content).toContainText('café')
    await expect(page.locator('#files-status-encoding')).toHaveText(/1252/)
    await editorOf(page).focus()
    await page.keyboard.press('Control+End')
    await page.keyboard.type('!')
    await page.keyboard.press('Control+s')
    await expect.poll(() => readFileSync(join(sandbox.projectFolder, 'latin.txt')).toString('latin1')).toBe('caf\u00e9\n!')
    expect(readFileSync(join(sandbox.projectFolder, 'latin.txt'))[3]).toBe(0xe9)
  } finally {
    await closeApp(app)
  }
})

test('leaving Files keeps its tabs and text, and coming back does not reload them', async () => {
  const sandbox = createSandbox()
  writeFileSync(join(sandbox.projectFolder, 'a.txt'), 'alpha\n')
  const { app, page } = await launchApp(sandbox)
  try {
    await openFiles(page)
    await row(page, 'a.txt').click({ modifiers: ['Control'] })
    await editorOf(page).focus()
    await page.keyboard.press('Control+End')
    await page.keyboard.type('draft')
    await expect(page.locator('.files-tab.active')).toHaveClass(/dirty/)
    await page.locator('#files-button').click()
    await expect(page.locator('#files-view')).toBeHidden()
    await page.locator('#files-button').click()
    await expect(page.locator('#files-view')).toBeVisible()
    await expect(page.locator('.files-tab.active')).toHaveClass(/dirty/)
    await expect(editorOf(page).content).toContainText('draft')
  } finally {
    await closeApp(app)
  }
})
