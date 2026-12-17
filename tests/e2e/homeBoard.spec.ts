import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const BOARD = ['welcome', 'needs', 'pr', 'limits', 'day', 'upnext', 'pip', 'tokens']
const order = (page: import('@playwright/test').Page): Promise<string[]> =>
  page.locator('.home-grid .home-card').evaluateAll(cards => cards.map(card => (card as HTMLElement).dataset.widget ?? ''))

test('a profile that never customised Home gets the Board, laid out without overlaps or clipping', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, { DAWSHA_HOME_ON_START: '1' })
  try {
    await page.setViewportSize({ width: 1600, height: 1000 })
    const home = page.locator('.home-view')
    await expect(home).toBeVisible()
    expect(await order(page)).toEqual(BOARD)
    await expect(home.locator('.hb-hello')).toHaveText(/Good (morning|afternoon|evening)|Working late/)
    await expect(page.locator('.home-card[data-widget="day"]').locator('.hb-day, .hw-empty')).toBeVisible()
    await expect(home.locator('.hb-say')).toBeVisible()

    await page.waitForTimeout(1500)
    const boxes = await home.locator('.home-grid > .home-card').evaluateAll(cards => cards.map(card => { const r = card.getBoundingClientRect(); return { id: (card as HTMLElement).dataset.widget, x: r.x, y: r.y, w: r.width, h: r.height } }))
    for (const [i, a] of boxes.entries()) for (const b of boxes.slice(i + 1)) {
      const apart = a.x + a.w <= b.x + 1 || b.x + b.w <= a.x + 1 || a.y + a.h <= b.y + 1 || b.y + b.h <= a.y + 1
      expect(apart, `${a.id} overlaps ${b.id}`).toBe(true)
    }

    // Every chip has one height and centred text.
    const chips = await home.locator('.home-card:is([data-widget=welcome], [data-widget=needs], [data-widget=pr], [data-widget=limits], [data-widget=day], [data-widget=upnext], [data-widget=pip], [data-widget=tokens]) .chip').evaluateAll(items => items.filter(item => (item as HTMLElement).offsetParent).map(item => { const r = item.getBoundingClientRect(); const s = getComputedStyle(item); return { h: Math.round(r.height), cls: item.className, display: s.display, align: s.alignItems, ok: item.scrollWidth <= item.clientWidth + 1 } }))
    expect(chips.length).toBeGreaterThan(0)
    for (const chip of chips) { expect(chip.h).toBe(22); expect(chip.align, chip.cls).toBe('center'); expect(chip.ok).toBe(true) }
  } finally {
    await closeApp(app)
  }
})

test('the Board reflows to two columns, then one, and nothing runs past its card at 1024 wide', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox, { DAWSHA_HOME_ON_START: '1' })
  try {
    const home = page.locator('.home-view')
    for (const [width, columns] of [[1500, 12], [1024, 6], [560, 1]] as const) {
      await page.setViewportSize({ width, height: 728 })
      await expect(home.locator('.home-grid')).toHaveCSS('--cols', String(columns))
      await page.waitForTimeout(500)
      const spill = await home.locator('.home-grid > .home-card').evaluateAll(cards => cards.flatMap(card => {
        const box = card.getBoundingClientRect()
        const wide = [...card.querySelectorAll<HTMLElement>('.chip, .hb-bar, .hb-card, .hb-tile, .btn')].filter(el => el.offsetParent && el.getBoundingClientRect().right > box.right + 1)
        return wide.map(el => `${(card as HTMLElement).dataset.widget}: ${el.className}`)
      }))
      expect(spill, `at ${width}px`).toEqual([])
      const wide = await home.evaluate(el => [...el.querySelectorAll<HTMLElement>('*')].filter(node => node.getBoundingClientRect().right > el.getBoundingClientRect().right + 1 && node.offsetParent).slice(0, 6).map(node => `${node.tagName}.${node.className}`))
      expect(wide, `home runs past its edge at ${width}px`).toEqual([])
    }
  } finally {
    await closeApp(app)
  }
})

test('Pip walks into its card on Home and its counters are saved in settings', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox({ settings: { companion: { enabled: true, introSeen: true, defaultedOn: true, accessory: 'cap' } } })
  const { app, page } = await launchApp(sandbox, { DAWSHA_HOME_ON_START: '1' })
  try {
    await page.setViewportSize({ width: 1600, height: 1000 })
    const card = page.locator('.home-card[data-widget="pip"]')
    await expect(card).toBeVisible()
    await card.scrollIntoViewIfNeeded()
    await expect(card.locator('.hb-pip-art svg').first()).toBeVisible()
    const pet = page.locator('#companion')
    await expect.poll(async () => {
      const [pip, c] = [await pet.boundingBox(), await card.boundingBox()]
      return !!pip && !!c && pip.x >= c.x && pip.x + pip.width <= c.x + c.width + 1 && pip.y >= c.y && pip.y + pip.height <= c.y + c.height + 1
    }, { timeout: 15_000 }).toBe(true)

    await card.locator('.hb-pip-art').click()
    await card.locator('.hb-pip-art').click()
    await expect(card.locator('.hb-tile', { hasText: 'Pets' }).locator('b')).toHaveText('2')
    await expect.poll(() => JSON.parse(readFileSync(join(sandbox.userData, 'settings.json'), 'utf8')).companion?.stats).toMatchObject({ [new Date().toLocaleDateString('en-CA')]: { pets: 2 } })
  } finally {
    await closeApp(app)
  }
})

test('a customised Home keeps its widgets', async () => {
  const sandbox = createSandbox({ settings: { homeLayout: { widgets: [{ id: 'todo' }, { id: 'week' }], density: 'compact', openOnStart: true } } })
  const { app, page } = await launchApp(sandbox, { DAWSHA_HOME_ON_START: '1' })
  try {
    await expect(page.locator('.home-view')).toBeVisible()
    await expect.poll(() => order(page)).toEqual(['todo', 'week'])
  } finally {
    await closeApp(app)
  }
})
