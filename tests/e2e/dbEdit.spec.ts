import { join } from 'node:path'
import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, openServicesPage } from './helpers'
import { codeMirrorEditor } from './support/editorPage'

const sqlEditor = (page: Page) => codeMirrorEditor(page, page.locator('.svc-sql-editor'))

async function run(app: ElectronApplication, file: string, sql: string, read = false): Promise<Record<string, unknown>[]> {
  return app.evaluate((_electron, args) => {
    const { DatabaseSync } = process.getBuiltinModule('node:sqlite') as typeof import('node:sqlite')
    const db = new DatabaseSync(args.file)
    try {
      if (!args.read) { db.exec(args.sql); return [] }
      return db.prepare(args.sql).all() as Record<string, unknown>[]
    } finally { db.close() }
  }, { file, sql, read })
}

const SEED = `CREATE TABLE customers (id INTEGER PRIMARY KEY, full_name TEXT NOT NULL, email TEXT UNIQUE, credit DECIMAL(10,2), active BOOLEAN NOT NULL DEFAULT 1);
  INSERT INTO customers (full_name, email, credit) VALUES ('Hannah Becker', 'hannah@x.example', 5000), ('Omar Haddad', 'omar@x.example', 25000.5), ('Priya Nair', 'priya@x.example', NULL);
  CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER, total REAL);
  INSERT INTO orders (customer_id, total) VALUES (1, 10), (2, 20);
  CREATE TABLE journal (note TEXT);
  INSERT INTO journal VALUES ('one');`

async function openTab(page: Page, name: string): Promise<void> {
  await page.locator('#services-button').click()
  await openServicesPage(page, name)
}

async function connect(page: Page, file: string, readOnly = false, name = 'Shop', first = true): Promise<void> {
  if (first) await openTab(page, 'Databases')
  await page.getByRole('button', { name: 'New connection' }).first().click()
  const dialog = page.locator('.db-dialog')
  await dialog.getByLabel('Connection name').fill(name)
  await page.getByRole('button', { name: 'Database type' }).first().click()
  await page.getByRole('option', { name: 'SQLite', exact: true }).click()
  await dialog.getByLabel('Database file').fill(file)
  if (!readOnly) await dialog.getByLabel('Read only').uncheck()
  await dialog.getByRole('button', { name: 'Save & Connect' }).click()
  await expect(dialog).toHaveCount(0)
}

const openTable = async (page: Page, name: RegExp): Promise<void> => {
  await page.locator('.db-tables').getByRole('treeitem', { name }).click()
  await expect(page.locator('.svc-grid-row').first()).toBeVisible()
}

const rowOf = (page: Page, text: string) => page.locator('.svc-grid-row').filter({ hasText: text })
const cell = (page: Page, text: string, column: number) => rowOf(page, text).locator(`[data-col="${column}"]`)

async function editCell(page: Page, text: string, column: number, value: string): Promise<void> {
  await cell(page, text, column).dblclick()
  const input = page.locator('.svc-grid-edit:not([hidden]) .cell-in')
  await expect(input).toBeFocused()
  await input.fill(value)
  await page.keyboard.press('Enter')
}

test('edit a cell, see the SQL, save, and the grid rereads what the database holds', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, SEED)
    await connect(page, file)
    await openTable(page, /customers/)
    await expect(page.locator('.svc-grid-head').first()).toContainText('key')
    await expect(page.locator('.svc-grid-head').first()).toContainText('integer')
    await expect(page.locator('.db-pend.idle')).toContainText('Double click a cell')
    await expect(page.locator('.db-status-line').first()).toContainText('Editing on, id identifies each row')

    await editCell(page, 'Hannah Becker', 2, 'hannah.becker@x.example')
    await expect(cell(page, 'Hannah Becker', 2)).toHaveClass(/chg/)
    await expect(page.locator('.db-pend')).toContainText('1 pending change')
    await expect(page.locator('.db-sqlprev')).toContainText(`UPDATE "customers" SET "email" = 'hannah.becker@x.example' WHERE "id" = 1;`)
    expect(await run(app, file, 'SELECT email FROM customers WHERE id = 1', true)).toEqual([{ email: 'hannah@x.example' }])

    await page.keyboard.press('Control+s')
    await expect(page.locator('.db-pend.idle')).toContainText('Saved 1 change to customers')
    await expect(cell(page, 'Hannah Becker', 2)).toHaveText('hannah.becker@x.example')
    await expect(cell(page, 'Hannah Becker', 2)).not.toHaveClass(/chg/)
    expect(await run(app, file, 'SELECT email FROM customers WHERE id = 1', true)).toEqual([{ email: 'hannah.becker@x.example' }])
  } finally { await closeApp(app) }
})

test('typed values are checked per column, Esc cancels, Delete sets NULL, Tab moves on', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, SEED)
    await connect(page, file)
    await openTable(page, /customers/)

    await cell(page, 'Omar Haddad', 3).dblclick()
    const input = page.locator('.svc-grid-edit:not([hidden]) .cell-in')
    await input.fill('12,5k')
    await page.keyboard.press('Enter')
    await expect(page.locator('.svc-grid-edit:not([hidden]) .tip.err')).toContainText('number like 12500.50')
    await expect(input).toBeFocused()
    await input.fill('12500.505')
    await page.keyboard.press('Enter')
    await expect(page.locator('.svc-grid-edit:not([hidden]) .tip.err')).toContainText('2 decimals')
    await page.keyboard.press('Escape')
    await expect(page.locator('.svc-grid-edit:not([hidden])')).toHaveCount(0)
    await expect(cell(page, 'Omar Haddad', 3)).not.toHaveClass(/chg/)

    await cell(page, 'Omar Haddad', 3).click()
    await page.keyboard.press('F2')
    await input.fill('100.5')
    await page.keyboard.press('Tab')
    await expect(page.locator('.svc-grid-edit:not([hidden])')).toHaveCount(1)
    await expect(cell(page, 'Omar Haddad', 3)).toHaveText('100.5')
    await page.keyboard.press('Escape')
    await expect(rowOf(page, 'Omar Haddad').locator('.chg')).toHaveCount(1)

    await cell(page, 'Omar Haddad', 2).click()
    await page.keyboard.press('Delete')
    await expect(cell(page, 'Omar Haddad', 2)).toHaveText('NULL')
    await expect(page.locator('.db-pend')).toContainText('1 pending change')
    await expect(page.locator('.db-pend')).toContainText('2 edits')
    await expect(page.locator('.db-sqlprev')).toContainText('"email" = NULL')

    await cell(page, 'Hannah Becker', 1).click()
    await page.keyboard.press('Delete')
    await expect(page.locator('.db-pend')).toContainText('full_name cannot be NULL')
    await expect(cell(page, 'Hannah Becker', 1)).not.toHaveClass(/chg/)

    await page.keyboard.press('Control+s')
    await expect(page.locator('.db-pend.idle')).toContainText('Saved 1 change')
    const rows = await run(app, file, 'SELECT full_name, email, credit FROM customers ORDER BY id', true)
    expect(rows[1]).toEqual({ full_name: 'Omar Haddad', email: null, credit: 100.5 })
  } finally { await closeApp(app) }
})

test('add a row, delete a row after a confirm naming it, and discard after a confirm naming the count', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, SEED)
    await connect(page, file)
    await openTable(page, /customers/)

    await page.locator('.db-doc-bar').getByRole('button', { name: 'Add row' }).click()
    const input = page.locator('.svc-grid-edit:not([hidden]) .cell-in')
    await expect(input).toBeFocused()
    await input.fill('Mariam Saleh')
    await page.keyboard.press('Tab')
    await input.fill('mariam@x.example')
    await page.keyboard.press('Enter')
    await expect(page.locator('.svc-grid-row.newrow')).toContainText('(auto)')
    await expect(page.locator('.svc-grid-row.newrow')).toContainText('default')
    await expect(page.locator('.db-sqlprev')).toContainText(`INSERT INTO "customers" ("full_name", "email") VALUES ('Mariam Saleh', 'mariam@x.example');`)

    await rowOf(page, 'Omar Haddad').hover()
    await rowOf(page, 'Omar Haddad').getByRole('button', { name: 'Delete Omar Haddad' }).click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText('Omar Haddad (id 2) will be removed from customers when you save')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(rowOf(page, 'Omar Haddad')).not.toHaveClass(/gone/)
    await rowOf(page, 'Omar Haddad').getByRole('button', { name: 'Delete Omar Haddad' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete Omar Haddad' }).click()
    await expect(rowOf(page, 'Omar Haddad')).toHaveClass(/gone/)
    await expect(page.locator('.db-sqlprev')).toContainText('DELETE FROM "customers" WHERE "id" = 2;')
    await rowOf(page, 'Omar Haddad').getByRole('button', { name: /Undo/ }).click()
    await expect(rowOf(page, 'Omar Haddad')).not.toHaveClass(/gone/)

    await page.locator('.db-pend').getByRole('button', { name: 'Discard' }).click()
    await expect(page.getByRole('alertdialog')).toContainText('The 1 new row you have not saved will be lost')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Discard 1 change' }).click()
    await expect(page.locator('.svc-grid-row.newrow')).toHaveCount(0)
    expect(await run(app, file, 'SELECT count(*) AS n FROM customers', true)).toEqual([{ n: 3 }])

    await page.locator('.db-doc-bar').getByRole('button', { name: 'Add row' }).click()
    await input.fill('Mariam Saleh')
    await page.keyboard.press('Enter')
    await rowOf(page, 'Priya Nair').getByRole('button', { name: 'Delete Priya Nair' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete Priya Nair' }).click()
    await page.keyboard.press('Control+s')
    await expect(page.locator('.db-pend.idle')).toContainText('Saved 2 changes')
    await expect(rowOf(page, 'Mariam Saleh')).toBeVisible()
    await expect(rowOf(page, 'Priya Nair')).toHaveCount(0)
    expect(await run(app, file, 'SELECT id, full_name, active FROM customers ORDER BY id', true)).toEqual([
      { id: 1, full_name: 'Hannah Becker', active: 1 }, { id: 2, full_name: 'Omar Haddad', active: 1 }, { id: 4, full_name: 'Mariam Saleh', active: 1 }
    ])
  } finally { await closeApp(app) }
})

test('a refused save shows the server message, keeps every change and the database unchanged', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, SEED)
    await connect(page, file)
    await openTable(page, /customers/)
    await editCell(page, 'Priya Nair', 1, 'Priya N.')
    await editCell(page, 'Priya N.', 2, 'hannah@x.example')
    await page.keyboard.press('Control+s')
    await expect(page.locator('.db-save-err')).toContainText('Save failed. Nothing was changed.')
    await expect(page.locator('.db-save-err')).toContainText('UNIQUE constraint failed: customers.email')
    await expect(page.locator('.db-pend')).toContainText('1 pending change')
    await expect(cell(page, 'Priya N.', 2)).toHaveClass(/bad/)
    expect(await run(app, file, 'SELECT full_name FROM customers WHERE id = 3', true)).toEqual([{ full_name: 'Priya Nair' }])

    await editCell(page, 'Priya N.', 2, 'priya.n@x.example')
    await expect(page.locator('.db-save-err')).toHaveCount(0)
    await page.keyboard.press('Control+s')
    await expect(page.locator('.db-pend.idle')).toContainText('Saved 1 change')
    expect(await run(app, file, 'SELECT full_name, email FROM customers WHERE id = 3', true)).toEqual([{ full_name: 'Priya N.', email: 'priya.n@x.example' }])
  } finally { await closeApp(app) }
})

test('only a result that is one table with its key can be edited; the rest says why', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, SEED)
    await connect(page, file)
    await page.locator('.db-toolbar').getByRole('button', { name: 'New query' }).click()
    const editor = sqlEditor(page).content
    const query = async (sql: string): Promise<void> => {
      await editor.click()
      await page.keyboard.press('Control+a')
      await page.keyboard.type(sql)
      await page.keyboard.press('Control+Enter')
    }
    const sqlDoc = page.locator('.db-sql')

    await query('SELECT c.full_name, o.total FROM customers c JOIN orders o ON o.customer_id = c.id')
    await expect(sqlDoc.locator('.svc-grid-row').first()).toBeVisible()
    await expect(sqlDoc.locator('.db-edit-notice')).toContainText('not the rows of one table')
    await cell(page, 'Hannah Becker', 0).dblclick()
    await expect(page.locator('.svc-cell-view')).toBeVisible()
    await page.keyboard.press('Escape')

    await query('SELECT full_name, email FROM customers')
    await expect(sqlDoc.locator('.db-edit-notice')).toContainText('leaves out id')

    await query('SELECT note FROM journal')
    await expect(sqlDoc.locator('.db-edit-notice')).toContainText('no primary key')

    await query('SELECT id, full_name AS who, upper(full_name) AS shout FROM customers ORDER BY id')
    await expect(sqlDoc.locator('.db-edit-notice')).toBeHidden()
    await expect(sqlDoc.locator('.svc-grid-head')).toContainText('key')
    await editCell(page, 'Omar Haddad', 1, 'Omar H.')
    await cell(page, 'OMAR HADDAD', 2).dblclick()
    await expect(page.locator('.db-edit-panel .db-pend')).toContainText('computed by the query')
    await page.keyboard.press('Control+s')
    await expect(sqlDoc.locator('.db-pend.idle')).toContainText('Saved 1 change to customers')
    await expect(cell(page, 'Omar H.', 1)).toBeVisible()
    expect(await run(app, file, 'SELECT full_name FROM customers WHERE id = 2', true)).toEqual([{ full_name: 'Omar H.' }])

    await query('SELECT id, full_name FROM customers')
    await editCell(page, 'Hannah Becker', 1, 'Hannah B.')
    await query('SELECT id FROM customers')
    await expect(page.getByRole('alertdialog')).toContainText('Run the query and discard 1 pending change?')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).click()
    await expect(sqlDoc.locator('.db-pend')).toContainText('1 pending change')
  } finally { await closeApp(app) }
})

test('a read only connection stays read only, and a view says why it cannot change', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, `${SEED} CREATE VIEW rich AS SELECT * FROM customers WHERE credit > 1000;`)
    await connect(page, file, true)
    await openTable(page, /customers/)
    await cell(page, 'Hannah Becker', 1).dblclick()
    await expect(page.locator('.svc-cell-view')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.db-doc-bar').getByRole('button', { name: 'Add row' })).toBeHidden()
    await expect(page.locator('.db-edit-panel')).toBeHidden()
  } finally { await closeApp(app) }
})

test('a view is shown read only with the reason', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, `${SEED} CREATE VIEW rich AS SELECT * FROM customers WHERE credit > 1000;`)
    await connect(page, file)
    await openTable(page, /rich/)
    await expect(page.locator('.db-edit-notice')).toContainText('rich is a view')
    await expect(page.locator('.db-doc-bar').getByRole('button', { name: 'Add row' })).toBeHidden()
  } finally { await closeApp(app) }
})

test('switching connection asks before it drops unsaved edits, and cancel keeps the connection', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'shop.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await run(app, file, SEED)
    await connect(page, file, false, 'Spare')
    await expect(page.getByRole('button', { name: 'Connection: Spare' })).toBeVisible()
    await expect(page.locator('.db-tables').getByRole('treeitem', { name: /customers/ })).toBeVisible()
    await connect(page, file, false, 'Shop', false)
    await openTable(page, /customers/)
    await editCell(page, 'Hannah Becker', 2, 'changed@x.example')
    await expect(page.locator('.db-pend')).toContainText('1 pending change')

    const picker = page.getByRole('button', { name: 'Connection: Shop' })
    await picker.click()
    await page.getByRole('menuitemradio', { name: /Spare/ }).click()
    const confirm = page.getByRole('alertdialog')
    await expect(confirm).toContainText('1 unsaved change')
    await expect(confirm).toContainText('customers')
    await confirm.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.getByRole('button', { name: 'Connection: Shop' })).toBeVisible()
    await expect(page.locator('.db-pend')).toContainText('1 pending change')
    await expect(cell(page, 'Hannah Becker', 2)).toHaveText('changed@x.example')

    await page.getByRole('button', { name: 'Connection: Shop' }).click()
    await page.getByRole('menuitemradio', { name: /Spare/ }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Discard 1 unsaved change' }).click()
    await expect(page.getByRole('button', { name: 'Connection: Spare' })).toBeVisible()
    await expect(page.locator('.db-pend')).toHaveCount(0)
    expect(await run(app, file, 'SELECT email FROM customers WHERE id = 1', true)).toEqual([{ email: 'hannah@x.example' }])
  } finally { await closeApp(app) }
})
