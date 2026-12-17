import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { CLASSIC_HOME, closeApp, createSandbox, launchApp } from './helpers'

const readSettings = (userData: string): any => JSON.parse(readFileSync(join(userData, 'settings.json'), 'utf8'))
const order = (page: import('@playwright/test').Page): Promise<string[]> =>
  page.locator('.home-grid .home-card').evaluateAll(cards => cards.map(card => (card as HTMLElement).dataset.widget ?? ''))

test('Home opens at start, keeps to-dos, and can be rearranged, resized and trimmed', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox({ settings: { homeLayout: CLASSIC_HOME } })
  const { app, page } = await launchApp(sandbox, { DAWSHA_HOME_ON_START: '1' })
  try {
    const home = page.locator('.home-view')
    await expect(home).toBeVisible()
    await expect(home.locator('.page-title')).toHaveText(/Good (morning|afternoon|evening)|Working late/)
    await expect(home.locator('.home-card')).toHaveCount(15)
    await page.screenshot({ path: test.info().outputPath('home.png') })

    // Brief: every tile keeps its label, fully visible, at whatever width the card gets.
    const tiles = await home.locator('.hw-card-brief .hw-stat').evaluateAll(items => items.map(item => {
      const label = item.querySelector<HTMLElement>('.hw-stat-label')
      const box = item.getBoundingClientRect()
      const at = label?.getBoundingClientRect()
      return { text: label?.textContent ?? '', visible: !!at && at.height > 0 && at.bottom <= box.bottom + 1 && at.right <= box.right + 1, top: Math.round(box.top) }
    }))
    expect(tiles).toHaveLength(6)
    expect(tiles.filter(tile => !tile.text || !tile.visible)).toEqual([])
    expect([1, 3, 6]).toContain(new Set(tiles.map(tile => tile.top)).size === 1 ? 6 : tiles.filter(tile => tile.top === tiles[0].top).length)

    const picker = home.locator('.hw-todo-project .select-menu-trigger')
    await expect(picker).toHaveText(/No project/)
    await expect(home.getByRole('button', { name: 'Clear done' })).toBeHidden()
    await home.locator('.home-card[data-widget="todo"]').screenshot({ path: 'test-results/home-default.png' })
    await picker.click()
    await page.getByRole('option', { name: 'Smoke' }).click()
    await expect(picker).toContainText('Smoke')
    await expect(page.locator('.select-menu-popover')).toHaveCount(0)
    await home.locator('.home-card[data-widget="todo"]').screenshot({ path: 'test-results/home-todo.png' })
    // A to-do is added from the keyboard, ticked and saved.
    await home.locator('.hw-todo-input').fill('Review the release notes')
    await home.locator('.hw-todo-input').press('Enter')
    await expect(home.locator('.hw-todo')).toHaveCount(1)
    await home.getByLabel('Done: Review the release notes').check()
    await expect(home.locator('.hw-todo.done')).toHaveCount(1)
    await expect.poll(() => readSettings(sandbox.userData).homeTodos?.[0]).toMatchObject({ text: 'Review the release notes', done: true })

    // Customize: move with the keyboard, resize, remove (and undo), add back.
    await home.getByRole('button', { name: 'Customize' }).click()
    await expect(home.locator('.home-editbar')).toBeVisible()
    const first = (await order(page))[0]
    await home.locator('.home-card').first().locator('.home-handle').press('ArrowRight')
    await expect.poll(async () => (await order(page))[1]).toBe(first)
    const todo = home.locator('.home-card[data-widget="todo"]')
    const width = Number(await todo.getAttribute('data-w'))
    await todo.locator('.home-handle').press('Shift+ArrowRight')
    await expect(todo).toHaveAttribute('data-w', String(width + 1))
    await todo.locator('.home-handle').press('Shift+ArrowDown')
    await home.getByRole('button', { name: 'Remove Usage' }).click()
    await expect(home.locator('.home-card[data-widget="usage"]')).toHaveCount(0)
    await page.screenshot({ path: test.info().outputPath('home-edit.png') })
    await home.locator('.home-gallery-item', { hasText: 'Usage' }).click()
    await expect(home.locator('.home-card[data-widget="usage"]')).toHaveCount(1)
    await home.getByRole('button', { name: 'Compact' }).click()
    await expect(home.locator('.home-grid')).toHaveAttribute('data-density', 'compact')
    await home.getByRole('button', { name: 'Done', exact: true }).click()
    await expect(home.locator('.home-editbar')).toBeHidden()

    await expect.poll(() => readSettings(sandbox.userData).homeLayout?.widgets?.find((w: { id: string }) => w.id === 'todo')?.w).toBe(width + 1)
    await expect.poll(() => readSettings(sandbox.userData).homeLayout?.density).toBe('compact')
  } finally {
    await closeApp(app)
  }
})

test('the e2e default still starts on Sessions', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await expect(page.locator('.home-view')).toBeHidden()
  } finally {
    await closeApp(app)
  }
})
