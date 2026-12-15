import { spawn, type ChildProcess } from 'node:child_process'
import { mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

// Throwaway capture spec for the Services area (task 1153). Not for commit.
const OUT = resolve(__dirname, '../../docs/mockups/shots-services')
const PORT = 31777
const SIZES = [
  { width: 1440, height: 900 },
  { width: 1024, height: 728 }
]

async function seedSqlite(app: ElectronApplication, file: string): Promise<void> {
  await app.evaluate((_electron, path) => {
    const { DatabaseSync } = process.getBuiltinModule('node:sqlite') as typeof import('node:sqlite')
    const db = new DatabaseSync(path)
    db.exec('CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT NOT NULL, city TEXT); CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER, total REAL, placed_on TEXT)')
    db.exec('BEGIN')
    const customers = db.prepare('INSERT INTO customers (name, city) VALUES (?, ?)')
    const cities = ['Riyadh', 'Jeddah', 'Cairo', 'Dubai']
    for (let i = 1; i <= 40; i++) customers.run('Sample customer ' + i, cities[i % cities.length])
    const orders = db.prepare('INSERT INTO orders (customer_id, total, placed_on) VALUES (?, ?, ?)')
    for (let i = 1; i <= 120; i++) orders.run((i % 40) + 1, i * 12.5, '2026-12-' + String((i % 28) + 1).padStart(2, '0'))
    db.exec('COMMIT')
    db.close()
  }, file)
}

async function openTab(page: Page, name: string): Promise<void> {
  const button = page.locator('#services-button')
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click()
  await page.locator('.services-view .svc-tabs').getByRole('button', { name, exact: true }).click()
}

async function pick(page: Page, label: string, option: string): Promise<void> {
  await page.getByRole('button', { name: label }).first().click()
  await page.getByRole('option', { name: option, exact: true }).click()
}

async function settle(page: Page): Promise<void> {
  await page.evaluate(() => document.fonts.ready)
  await page.waitForTimeout(600)
}

async function shot(page: Page, size: string, name: string): Promise<void> {
  await settle(page)
  await page.screenshot({ path: join(OUT, `app-${size}-${name}.png`) })
}

for (const { width, height } of SIZES) {
  const size = `${width}x${height}`

  test(`services screenshots at ${size}`, async () => {
    test.setTimeout(240_000)
    mkdirSync(OUT, { recursive: true })
    const sandbox = createSandbox()
    const dbFile = join(sandbox.root, 'shop.db')
    const server: ChildProcess = spawn(process.execPath, ['-e', `require('http').createServer((q,s)=>s.end('ok')).listen(${PORT},'127.0.0.1');setInterval(()=>{let x=0;for(let i=0;i<3e6;i++)x+=i},50)`], { stdio: 'ignore', windowsHide: true })
    const { app, page } = await launchApp(sandbox)
    try {
      await page.setViewportSize({ width, height })

      // Performance with a live service
      await openTab(page, 'Performance')
      const item = page.locator('.svc-mon-item', { hasText: `:${PORT}` })
      await expect(item).toBeVisible({ timeout: 20_000 })
      await item.click()
      await expect(page.locator('.svc-mon-head h3')).toContainText(`:${PORT}`)
      const points = (sel: string) => page.locator(`.svc-graph[data-graph=${sel}] polyline`).getAttribute('points').then((v) => (v ?? '').split(' ').filter(Boolean).length)
      await expect.poll(() => points('memory'), { timeout: 30_000 }).toBeGreaterThan(4)
      await expect.poll(() => points('cpu'), { timeout: 30_000 }).toBeGreaterThan(4)
      await page.evaluate(() => { let el: HTMLElement | null = document.querySelector('.svc-mon-head') as HTMLElement | null; while (el) { if (el.scrollHeight > el.clientHeight + 4 && /(auto|scroll)/.test(getComputedStyle(el).overflowY)) el.scrollTop = 0; el = el.parentElement } })
      await shot(page, size, 'performance')

      // SQLite connection in Databases
      await seedSqlite(app, dbFile)
      await openTab(page, 'Databases')
      await page.getByRole('button', { name: 'New connection' }).first().click()
      const dialog = page.locator('.db-dialog')
      await expect(dialog.getByRole('heading', { name: 'New connection' })).toBeVisible()
      await dialog.getByLabel('Connection name').fill('Sample shop')
      await pick(page, 'Database type', 'SQLite')
      await dialog.getByLabel('Database file').fill(dbFile)
      await dialog.getByRole('button', { name: 'Save & Connect' }).click()
      await expect(dialog).toHaveCount(0)
      const tables = page.locator('.db-tables')
      await expect(tables.getByRole('button', { name: /orders/ })).toBeVisible()
      console.log(`[probe ${size}] db-tables`, JSON.stringify(await tables.evaluate((el) => { const r = el.getBoundingClientRect(); const side = el.closest('.db-side')!.getBoundingClientRect(); return { top: r.top, height: r.height, scrollH: el.scrollHeight, sideTop: side.top, sideH: side.height, sideScrollH: (el.closest('.db-side') as HTMLElement).scrollHeight } })))
      await shot(page, size, 'databases-list')
      // At narrow widths the table list can sit under the Columns label, so a plain click is intercepted; dispatch it directly.
      await tables.getByRole('button', { name: /orders/ }).dispatchEvent('click')
      await expect(page.locator('.db-columns')).toContainText('total')
      await shot(page, size, 'databases')

      // New connection dialog (with a connection already saved)
      await page.locator('.db-bar').getByRole('button', { name: 'New connection' }).click()
      await expect(page.locator('.db-dialog').getByRole('heading', { name: 'New connection' })).toBeVisible()
      await shot(page, size, 'new-connection')
      await page.locator('.db-dialog').getByRole('button', { name: 'Cancel' }).click()
      await expect(page.locator('.db-dialog')).toHaveCount(0)

      // Discover local databases
      await page.locator('.db-bar .db-picker').click()
      await page.getByRole('menuitem', { name: 'Discover local databases' }).click()
      await expect(page.locator('.db-dialog').getByRole('heading', { name: 'Discover local databases' })).toBeVisible()
      await page.waitForTimeout(1500)
      await shot(page, size, 'discover')
      await page.locator('.db-dialog').getByRole('button', { name: 'Cancel' }).click()
      await expect(page.locator('.db-dialog')).toHaveCount(0)

      // SQL runner with a query run
      await page.getByRole('button', { name: 'Open in SQL' }).click()
      const editor = page.locator('.svc-sql-editor .cm-content')
      await expect(editor).toContainText('FROM "orders"')
      await editor.click()
      await page.keyboard.press('Control+a')
      await page.keyboard.type('SELECT o.id, c.name, c.city, o.total FROM orders o JOIN customers c ON c.id = o.customer_id ORDER BY o.total DESC')
      await page.keyboard.press('Control+Enter')
      await expect(page.locator('.db-sql h4')).toContainText('rows')
      await expect(page.locator('.svc-grid-row').first()).toBeVisible()
      await shot(page, size, 'sql')
    } finally {
      server.kill()
      await closeApp(app)
    }
  })
}
