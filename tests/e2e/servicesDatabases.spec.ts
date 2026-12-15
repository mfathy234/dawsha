import { join } from 'node:path'
import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

async function seedSqlite(app: ElectronApplication, file: string): Promise<void> {
  await app.evaluate((_electron, path) => {
    const { DatabaseSync } = process.getBuiltinModule('node:sqlite') as typeof import('node:sqlite')
    const db = new DatabaseSync(path)
    db.exec('CREATE TABLE orders (id INTEGER PRIMARY KEY, customer TEXT NOT NULL, total REAL); CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT)')
    db.exec('BEGIN')
    const insert = db.prepare('INSERT INTO orders (customer, total) VALUES (?, ?)')
    for (let i = 1; i <= 1200; i++) insert.run('customer ' + i, i)
    db.exec('COMMIT')
    db.close()
  }, file)
}

async function openTab(page: Page, name: string): Promise<void> {
  await page.locator('#services-button').click()
  await page.locator('.services-view .svc-tabs').getByRole('button', { name, exact: true }).click()
}

async function pick(page: Page, label: string, option: string): Promise<void> {
  await page.getByRole('button', { name: label }).first().click()
  await page.getByRole('option', { name: option, exact: true }).click()
}

async function addSqlite(page: Page, name: string, file: string, readOnly: boolean): Promise<void> {
  await page.locator('.db-bar').getByRole('button', { name: 'New connection' }).click()
  const dialog = page.locator('.db-dialog')
  await expect(dialog.getByRole('heading', { name: 'New connection' })).toBeVisible()
  await dialog.getByLabel('Connection name').fill(name)
  await pick(page, 'Database type', 'SQLite')
  await dialog.getByLabel('Database file').fill(file)
  if (!readOnly) await dialog.getByLabel('Read only').uncheck()
  await dialog.getByRole('button', { name: 'Save & Connect' }).click()
  await expect(dialog).toHaveCount(0)
}

test('add a SQLite connection, browse it, run SQL and remove it', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'store.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await seedSqlite(app, file)
    await openTab(page, 'Databases')
    await expect(page.getByRole('heading', { name: 'No database connections yet' })).toBeVisible()

    await page.getByRole('button', { name: 'New connection' }).first().click()
    const dialog = page.locator('.db-dialog')
    await dialog.getByLabel('Connection name').fill('Local file')
    await pick(page, 'Database type', 'SQLite')
    await dialog.getByLabel('Database file').fill(join(sandbox.root, 'missing.db'))
    await dialog.getByRole('button', { name: 'Test connection' }).click()
    await expect(dialog.locator('.db-status')).toContainText('not found')
    await dialog.getByLabel('Database file').fill(file)
    await dialog.getByRole('button', { name: 'Test connection' }).click()
    await expect(dialog.locator('.db-status')).toContainText('Connection works')
    await dialog.getByRole('button', { name: 'Save & Connect' }).click()
    await expect(dialog).toHaveCount(0)

    const tables = page.locator('.db-tables')
    await expect(tables.getByRole('button', { name: /orders/ })).toBeVisible()
    await expect(tables.getByRole('button', { name: /notes/ })).toBeVisible()
    await tables.getByRole('button', { name: /orders/ }).click()
    await expect(page.locator('.db-columns')).toContainText('customer')
    await expect(page.locator('.db-status-line')).toContainText('First 50 rows')
    const rendered = await page.locator('.svc-grid-row').count()
    expect(rendered).toBeGreaterThan(5)
    expect(rendered).toBeLessThan(40)
    await page.getByLabel('Filter rows').fill('customer 7')
    await expect(page.locator('.db-status-line')).toContainText('rows match')

    await page.getByRole('button', { name: 'Open in SQL' }).click()
    await expect(page.locator('.svc-sql-editor .cm-content')).toContainText('FROM "orders"')
    const editor = page.locator('.svc-sql-editor .cm-content')
    await editor.click()
    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT * FROM orders ORDER BY id')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-sql h4')).toContainText('1,000 rows')
    await expect(page.locator('.db-status-line')).toContainText('first 1,000 rows')
    const csvRows = await page.locator('.svc-grid-row').count()
    expect(csvRows).toBeLessThan(60)
    await page.getByRole('button', { name: 'Copy as CSV' }).click()
    await expect(page.getByRole('button', { name: 'Copied' })).toBeVisible()
    const csv = await app.evaluate(({ clipboard }) => clipboard.readText())
    expect(csv.split('\r\n')[0]).toBe('id,customer,total')
    expect(csv.split('\r\n')).toHaveLength(1001)

    await editor.click()
    await page.keyboard.press('Control+a')
    await page.keyboard.type('DELETE FROM orders')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-status-line')).toContainText('Local file is read only')
    await expect(page.locator('.overlay')).toHaveCount(0)

    await page.locator('.db-bar .db-picker').click()
    await page.getByRole('button', { name: 'Remove Local file' }).click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText('Local file')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('.db-picker')).toContainText('Local file')
    await page.locator('.db-bar .db-picker').click()
    await page.getByRole('button', { name: 'Remove Local file' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Remove Local file' }).click()
    await expect(page.getByRole('heading', { name: 'No database connections yet' })).toBeVisible()
  } finally { await closeApp(app) }
})

test('a write on a normal connection shows the statement and waits for the confirm', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'store.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await seedSqlite(app, file)
    await openTab(page, 'SQL')
    await page.getByRole('button', { name: 'New connection' }).first().click()
    const dialog = page.locator('.db-dialog')
    await dialog.getByLabel('Connection name').fill('Scratch')
    await pick(page, 'Database type', 'SQLite')
    await dialog.getByLabel('Database file').fill(file)
    await dialog.getByLabel('Read only').uncheck()
    await dialog.getByRole('button', { name: 'Save & Connect' }).click()
    await expect(dialog).toHaveCount(0)

    const editor = page.locator('.svc-sql-editor .cm-content')
    await editor.click()
    await page.keyboard.press('Control+a')
    await page.keyboard.type('DELETE FROM orders WHERE id = 1')
    await page.keyboard.press('Control+Enter')
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText('DELETE FROM orders WHERE id = 1')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('.db-sql h4')).not.toContainText('affected')

    await page.keyboard.press('Control+Enter')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Run on Scratch' }).click()
    await expect(page.locator('.db-sql h4')).toContainText('1 row affected')

    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT COUNT(*) AS n FROM orders')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.svc-grid-row').first()).toContainText('1,199'.replace(',', ''))
  } finally { await closeApp(app) }
})

test('Discover local databases lists what is open and falls back to manual entry', async () => {
  const { app, page } = await launchApp(createSandbox())
  try {
    await openTab(page, 'Databases')
    await page.getByRole('button', { name: 'Discover local databases' }).first().click()
    const dialog = page.locator('.db-dialog')
    await expect(dialog.getByRole('heading', { name: 'Discover local databases' })).toBeVisible()
    await expect(dialog.locator('.db-found .db-found-row, .db-found .db-note')).not.toHaveCount(0)
    await expect(dialog.locator('.db-found .db-note').filter({ hasText: 'Looking for' })).toHaveCount(0)
    await dialog.getByRole('button', { name: 'Enter manually' }).click()
    await expect(dialog.getByRole('heading', { name: 'New connection' })).toBeVisible()
    await dialog.getByRole('button', { name: 'Discover local databases' }).click()
    await expect(dialog.getByRole('heading', { name: 'Discover local databases' })).toBeVisible()
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(dialog).toHaveCount(0)
  } finally { await closeApp(app) }
})
