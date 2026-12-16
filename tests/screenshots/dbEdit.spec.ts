import { mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test, type ElectronApplication, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, openServicesPage } from '../e2e/helpers'

const OUT = process.env.DAWSHA_SHOTS_OUT ?? resolve(__dirname, '../../test-results/db-edit-shots')

const SEED = `CREATE TABLE Customers (CustomerId INTEGER PRIMARY KEY, FullName NVARCHAR(120) NOT NULL, Email NVARCHAR(200) UNIQUE, CreditLimit DECIMAL(10,2), CreatedAt DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, IsActive BOOLEAN NOT NULL DEFAULT 1);
  INSERT INTO Customers (FullName, Email, CreditLimit, CreatedAt, IsActive) VALUES
  ('Hannah Becker', 'hannah.becker@lindenco.example', 5000, '2026-03-02 09:14:00', 1), ('Ahmed Samir', 'ahmed.samir@nilesoft.example', 12000, '2026-03-11 13:40:22', 1),
  ('ليلى الحداد', 'laila.haddad@mansour.example', NULL, '2026-03-28 08:05:10', 1), ('Omar Haddad', 'omar@haddadtrading.example', 25000.5, '2026-04-19 16:22:47', 1),
  ('Priya Nair', 'priya.nair@kestrel.example', 8000, '2026-05-06 11:31:09', 0), ('Tomas Vidal', NULL, NULL, '2026-05-30 10:02:33', 1),
  ('Nour Eldin', 'nour@harbor.example', 3500, '2026-06-14 19:48:01', 1), ('Elena Rossi', 'elena.rossi@verona.example', 18250.75, '2026-07-21 07:15:56', 1);
  CREATE TABLE Orders (OrderId INTEGER PRIMARY KEY, CustomerId INTEGER, Total REAL);
  INSERT INTO Orders (CustomerId, Total) VALUES (1, 480.2), (2, 1299);`

async function sql(app: ElectronApplication, file: string, text: string): Promise<void> {
  await app.evaluate((_electron, args) => {
    const { DatabaseSync } = process.getBuiltinModule('node:sqlite') as typeof import('node:sqlite')
    const db = new DatabaseSync(args.file)
    db.exec(args.text)
    db.close()
  }, { file, text })
}

const row = (page: Page, text: string) => page.locator('.svc-grid-row').filter({ hasText: text })
const shot = async (page: Page, name: string): Promise<void> => { mkdirSync(OUT, { recursive: true }); await page.waitForTimeout(400); await page.screenshot({ path: join(OUT, `${name}.png`) }) }

test('database edit states', async () => {
  const sandbox = createSandbox()
  const file = join(sandbox.root, 'sales.db')
  const { app, page } = await launchApp(sandbox)
  try {
    await app.evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].setContentSize(1024, 728) })
    await sql(app, file, SEED)
    await page.locator('#services-button').click()
    await openServicesPage(page, 'Databases')
    await page.getByRole('button', { name: 'New connection' }).first().click()
    const dialog = page.locator('.db-dialog')
    await dialog.getByLabel('Connection name').fill('Sales')
    await page.getByRole('button', { name: 'Database type' }).first().click()
    await page.getByRole('option', { name: 'SQLite', exact: true }).click()
    await dialog.getByLabel('Database file').fill(file)
    await dialog.getByLabel('Read only').uncheck()
    await dialog.getByRole('button', { name: 'Save & Connect' }).click()
    await page.locator('.db-tables').getByRole('treeitem', { name: /Customers/ }).click()
    await expect(page.locator('.svc-grid-row').first()).toBeVisible()
    await shot(page, '1-live')

    const input = page.locator('.svc-grid-edit:not([hidden]) .cell-in')
    await row(page, 'Hannah').locator('[data-col="2"]').dblclick()
    await input.fill('hannah@lindenco.example')
    await page.keyboard.press('Enter')
    await row(page, 'Omar').locator('[data-col="1"]').dblclick()
    await shot(page, '2-editing')
    await page.keyboard.press('Escape')

    await row(page, 'Ahmed').locator('[data-col="3"]').dblclick()
    await input.fill('12,5k')
    await page.keyboard.press('Enter')
    await shot(page, '3-invalid')
    await page.keyboard.press('Escape')

    await row(page, 'Omar').locator('[data-col="3"]').click()
    await page.keyboard.press('Delete')
    await page.locator('.db-doc-bar').getByRole('button', { name: 'Add row' }).click()
    await input.fill('Mariam Saleh')
    await page.keyboard.press('Tab')
    await input.fill('mariam.saleh@nilesoft.example')
    await page.keyboard.press('Enter')
    await shot(page, '4-null-and-new-row')

    await row(page, 'Omar').getByRole('button', { name: 'Delete Omar Haddad' }).click()
    await shot(page, '5-delete-confirm')
    await page.getByRole('alertdialog').getByRole('button', { name: 'Delete Omar Haddad' }).click()
    await row(page, 'Tomas').locator('[data-col="2"]').dblclick()
    await input.fill('hannah@lindenco.example')
    await page.keyboard.press('Enter')
    await page.keyboard.press('Control+s')
    await expect(page.locator('.db-save-err')).toBeVisible()
    await shot(page, '6-save-error')

    await page.locator('.db-pend').getByRole('button', { name: 'Discard' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: /Discard/ }).click()
    await page.locator('.db-toolbar').getByRole('button', { name: 'New query' }).click()
    const editor = page.locator('.svc-sql-editor .cm-content')
    await editor.click()
    await page.keyboard.press('Control+a')
    await page.keyboard.type('SELECT c.FullName, c.Email, o.Total FROM Customers c JOIN Orders o ON o.CustomerId = c.CustomerId')
    await page.keyboard.press('Control+Enter')
    await expect(page.locator('.db-edit-notice')).toBeVisible()
    await shot(page, '7-read-only-result')
  } finally { await closeApp(app) }
})
