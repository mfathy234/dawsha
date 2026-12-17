import { join } from 'node:path'
import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, openServicesPage } from './helpers'
import { codeMirrorEditor } from './support/editorPage'

const sqlEditor = (page: Page) => codeMirrorEditor(page, page.locator('.svc-sql-editor'))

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
  await openServicesPage(page, name)
}

async function pick(page: Page, label: string, option: string): Promise<void> {
  await page.getByRole('button', { name: label }).first().click()
  await page.getByRole('option', { name: option, exact: true }).click()
}

async function addSqlite(page: Page, name: string, file: string, readOnly: boolean): Promise<void> {
  await page.locator('.db-toolbar').getByRole('button', { name: 'New connection' }).click()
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
    await expect(tables.getByRole('treeitem', { name: /orders/ })).toBeVisible()
    await expect(tables.getByRole('treeitem', { name: /notes/ })).toBeVisible()
    // A click opens a table in a preview tab that the next click replaces.
    await tables.getByRole('treeitem', { name: /notes/ }).click()
    await expect(page.getByRole('tab', { name: 'notes' })).toBeVisible()
    await tables.getByRole('treeitem', { name: /orders/ }).click()
    await expect(page.getByRole('tab', { name: 'orders' })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByRole('tab')).toHaveCount(1)
    await tables.getByRole('button', { name: 'Show columns of orders' }).click()
    await expect(page.locator('.db-columns')).toContainText('customer')
    const rendered = await page.locator('.svc-grid-row').count()
    expect(rendered).toBeGreaterThan(5)
    expect(rendered).toBeLessThan(60)
    await expect(page.locator('.db-status-line')).toContainText('500 rows')

    // Sort by a header, pick a cell, copy it.
    await page.getByTitle('Sort by id').click()
    await page.getByTitle('Sort by id').click()
    await expect(page.locator('.svc-grid-row').first()).toContainText('customer 500')
    await page.locator('.svc-grid-row').first().locator('[data-col="1"]').click()
    await page.keyboard.press('Control+c')
    expect(await app.evaluate(({ clipboard }) => clipboard.readText())).toBe('customer 500')
    await page.keyboard.press('Enter')
    await expect(page.locator('.svc-cell-view pre')).toHaveText('customer 500')
    await page.keyboard.press('Escape')
    await expect(page.locator('.svc-cell-view')).toHaveCount(0)

    await page.getByLabel('Filter rows').fill('customer 7')
    await expect(page.locator('.svc-grid-row').first()).toContainText('customer 7')
    await expect(page.locator('.db-status-line')).toContainText('match the filter')

    await page.locator('.db-doc-bar').getByRole('button', { name: 'Query' }).click()
    await expect(page.getByRole('tab', { name: 'Query 1' })).toHaveAttribute('aria-selected', 'true')
    await expect(sqlEditor(page).content).toContainText('FROM "orders"')
    const editor = sqlEditor(page).content
    await editor.click()
    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT * FROM orders ORDER BY id')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-sql .db-status-line')).toContainText('1,000 rows')
    await expect(page.locator('.db-sql .db-status-line')).toContainText('first 1,000 rows')
    const csvRows = await page.locator('.db-sql .svc-grid-row').count()
    expect(csvRows).toBeLessThan(60)
    await page.locator('.db-sql').getByRole('button', { name: 'Export…' }).click()
    await page.getByRole('menuitem', { name: 'CSV', exact: true }).click()
    await expect(page.locator('.db-sql .db-status-line')).toContainText('Copied 1,000 rows as CSV')
    const csv = await app.evaluate(({ clipboard }) => clipboard.readText())
    expect(csv.split('\r\n')[0]).toBe('id,customer,total')
    expect(csv.split('\r\n')).toHaveLength(1001)

    await page.locator('.db-sql').getByRole('button', { name: 'Explain' }).click()
    await expect(page.locator('.db-sql .db-plan')).toContainText(/SCAN|SEARCH/)
    await expect(page.locator('.db-sql .db-status-line')).toContainText('the query was not run')

    await editor.click()
    await page.keyboard.press('Control+a')
    await page.keyboard.type('DELETE FROM orders')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-sql .db-error')).toContainText('Local file is read only')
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
    await openTab(page, 'Databases')
    await page.getByRole('button', { name: 'New connection' }).first().click()
    const dialog = page.locator('.db-dialog')
    await dialog.getByLabel('Connection name').fill('Scratch')
    await pick(page, 'Database type', 'SQLite')
    await dialog.getByLabel('Database file').fill(file)
    await dialog.getByLabel('Read only').uncheck()
    await dialog.getByRole('button', { name: 'Save & Connect' }).click()
    await expect(dialog).toHaveCount(0)

    await page.locator('.db-toolbar').getByRole('button', { name: 'New query' }).click()
    const editor = sqlEditor(page).content
    await editor.click()
    await page.keyboard.press('Control+a')
    await page.keyboard.type('DELETE FROM orders WHERE id = 1')
    await page.keyboard.press('Control+Enter')
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText('DELETE FROM orders WHERE id = 1')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.locator('.db-sql .db-status-line')).not.toContainText('affected')

    await page.keyboard.press('Control+Enter')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Run on Scratch' }).click()
    await expect(page.locator('.db-sql .db-status-line')).toContainText('1 row affected')

    // Ctrl+Enter runs only the selected statement.
    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT 1 AS one;')
    await page.keyboard.press('Enter')
    await page.keyboard.type('SELECT 2 AS two;')
    await page.keyboard.press('Shift+Home')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-sql .svc-grid-head')).toContainText('two')
    await expect(page.locator('.db-sql .svc-grid-head')).not.toContainText('one')

    // With nothing selected, Ctrl+Enter runs the statement the cursor is in.
    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT 1 AS one;')
    await page.keyboard.press('Enter')
    await page.keyboard.type('SELECT 2 AS two;')
    await page.keyboard.press('Control+Home')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-sql .svc-grid-head')).toContainText('one')
    await expect(page.locator('.db-sql .svc-grid-head')).not.toContainText('two')

    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT * FROM nope')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-sql .db-error')).toContainText('no such table')
    await expect(page.locator('.db-sql .svc-grid')).toBeHidden()

    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT COUNT(*) AS n FROM orders')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-sql .svc-grid-row').first()).toContainText('1199')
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
