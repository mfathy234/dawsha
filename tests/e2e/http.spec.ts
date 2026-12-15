import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { DEFAULT_APPEARANCE, DESKTOP_APP_STYLE } from '../../src/shared/appearance'
import type { HttpApi } from '../../src/shared/http/api'
import { closeApp, createSandbox, launchApp } from './helpers'
import { codeMirrorEditor } from './support/editorPage'

const hxBody = (page: Page) => codeMirrorEditor(page, page.locator('.hx-cm'))

const CURL = "curl -X POST 'https://example.test/api/items?page=2' -H 'Content-Type: application/json' -H 'Authorization: Bearer abc123' --data-raw '{\"name\":\"Ada\"}'"

async function useFakeHttp(page: Page): Promise<void> {
  await page.evaluate(() => window.localStorage.setItem('dawsha.http.fake', '1'))
  await page.reload()
  await page.waitForSelector('html[data-ready="true"]', { timeout: 30_000 })
}

async function openHttp(page: Page): Promise<void> {
  await page.locator('#http-button').click()
  await expect(page.locator('#http-view')).toBeVisible()
  await expect(page.locator('.hx-tree .hx-node', { hasText: 'Service stock' }).first()).toBeVisible()
}

async function pasteInto(page: Page, selector: string, text: string): Promise<void> {
  await page.locator(selector).focus()
  await page.evaluate(([target, value]) => {
    const data = new DataTransfer()
    data.setData('text', value)
    document.querySelector(target)!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  }, [selector, text])
}

test('the HTTP tab opens a pasted curl, sends it, saves it to a collection and switches the environment', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await openHttp(page)
    await expect(page.locator('.hx-rtab')).toHaveCount(1)

    await pasteInto(page, '#hx-url', CURL)
    await expect(page.locator('.hx-rtab.on')).toContainText('Pasted curl')
    await expect(page.locator('#hx-url')).toHaveValue('https://example.test/api/items')
    await expect(page.locator('#hx-method')).toContainText('POST')
    await expect(page.locator('.hx-rtab.on .hx-dirty')).toBeVisible()
    await expect(page.locator('[data-req-tab="params"]')).toContainText('1')
    await expect(page.locator('[data-req-tab="headers"]')).toBeVisible()

    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await expect(page.locator('.hx-pretty')).toContainText('"ok"')

    await page.keyboard.press('Control+s')
    const dialog = page.getByRole('dialog', { name: 'Save request' })
    await expect(dialog).toBeVisible()
    await dialog.getByRole('button', { name: 'Save request' }).click()
    await expect(dialog).toBeHidden()
    await expect(page.locator('.hx-tree .hx-node', { hasText: 'Pasted curl' })).toBeVisible()
    await expect(page.locator('.hx-rtab.on .hx-dirty')).toHaveCount(0)

    await expect(page.locator('#hx-env')).toContainText('local')
    await page.locator('#hx-env').click()
    await page.getByRole('menuitem', { name: /^dev/ }).click()
    await expect(page.locator('#hx-env')).toContainText('dev')

    await page.locator('#hx-env').click()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('menu')).toHaveCount(0)

    await page.keyboard.press('Control+t')
    await expect(page.locator('.hx-rtab')).toHaveCount(3)
    await page.keyboard.press('Control+w')
    await expect(page.locator('.hx-rtab')).toHaveCount(2)
  } finally {
    await closeApp(app)
  }
})

test('the environments screen hides secrets until they are shown, and the runner and mock screens render', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await openHttp(page)
    await page.locator('[data-rail="envs"]').click()
    await page.locator('[data-env="env-local"]').click()
    const token = page.getByLabel('Current value').nth(2)
    await expect(token).toHaveAttribute('type', 'password')
    await page.locator('#hx-reveal').click()
    await expect(page.getByLabel('Current value').nth(2)).toHaveValue('eyJhbGciOiJSUzI1NiIs')
    await expect(page.locator('#hx-make-active')).toBeDisabled()

    await page.locator('[data-rail="runner"]').click()
    await page.locator('#hx-run').click()
    await expect(page.locator('.hx-runrow').first()).toBeVisible()
    await expect(page.locator('.hx-summary')).toContainText('requests')

    await page.locator('[data-rail="mocks"]').click()
    await expect(page.getByRole('switch', { name: /Start Service stock mock/ })).toBeVisible()
    await page.getByRole('switch', { name: /Start Service stock mock/ }).click()
    await expect(page.locator('[data-hit-log] tr').first()).toBeVisible()
  } finally {
    await closeApp(app)
  }
})

test('an agent approval appears in the session HTTP tab and Allow or Deny answers it', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
    await expect(page.locator('.pane')).toHaveCount(1)
    const paneId = (await page.locator('.pane').first().getAttribute('data-pane-id'))!
    await page.locator('#layout-panel').click()
    const panel = page.locator('.side-panel')
    await expect(panel.getByRole('tab', { name: /^HTTP/ })).toBeVisible()
    await panel.getByRole('tab', { name: /^HTTP/ }).click()
    await expect(panel.locator('.hx-panel')).toBeVisible()
    await expect(panel.locator('#hx-quick-send')).toBeDisabled()

    const emit = (url: string): Promise<void> => page.evaluate(([id, target]) => { (window as unknown as { __dawshaHttpFake: { emitApproval(p: object): void } }).__dawshaHttpFake.emitApproval({ url: target, caller: { kind: 'agent', paneId: id, agent: 'claude', title: 'Smoke' } }) }, [paneId, url])
    await emit('https://localhost:2007/api/one')
    const card = panel.locator('.hx-approval')
    await expect(card).toContainText('POST')
    await expect(card).toContainText('/api/one')
    await expect(panel.getByRole('tab', { name: /^HTTP, 1/ })).toBeVisible()
    await card.getByRole('button', { name: /^Allow/ }).click()
    await expect(card).toHaveCount(0)

    await emit('https://localhost:2007/api/two')
    await expect(card).toContainText('/api/two')
    await card.getByRole('button', { name: /^Deny/ }).click()
    await expect(card).toHaveCount(0)

    await panel.locator('#hx-quick-url').fill('GET {{baseUrl}}/api/v1/service-stock')
    await panel.locator('#hx-quick-send').click()
    await expect(panel.locator('.hx-call').first()).toContainText('/api/v1/service-stock')
    await panel.locator('.hx-call').first().click()
    await expect(panel.locator('.hx-call .hx-json')).toContainText('items')
  } finally {
    await closeApp(app)
  }
})

test('Settings > HTTP sets agent access and confirms clearing history by name', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await page.keyboard.press('Control+,')
    await page.getByRole('tab', { name: 'HTTP', exact: true }).click()
    const access = page.locator('#http-agent-access')
    await expect(access).toContainText('Never ask')
    await access.click()
    await page.getByRole('menuitem', { name: /Ask for writes/ }).click()
    await expect(access).toContainText('Ask for writes')
    await page.locator('#http-clear-history').click()
    const dialog = page.getByRole('alertdialog', { name: 'Clear history?' })
    await expect(dialog).toBeVisible()
    await expect(dialog.getByRole('button', { name: /^Clear \d+ requests?$/ })).toBeVisible()
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await page.locator('#http-clear-cookies').click()
    await expect(page.getByRole('alertdialog', { name: 'Clear cookies?' }).getByRole('button', { name: /^Delete \d+ cookies?$/ })).toBeVisible()
    await page.keyboard.press('Escape')
  } finally {
    await closeApp(app)
  }
})

async function hoverVar(page: Page, scope: string, name: string): Promise<void> {
  const span = page.locator(`${scope} .hx-v[data-var="${name}"]`).first()
  // The coloured mirror follows the input's scroll one animation frame after a key; on a slow runner the
  // box is read before that frame. Wait until the span sits inside its field and stops moving.
  let last = ''
  await expect.poll(async () => {
    const state = await span.evaluate((el) => {
      const box = el.getBoundingClientRect()
      const field = (el.closest('.hx-vf') ?? el.parentElement ?? el).getBoundingClientRect()
      const inside = box.left >= field.left - 1 && box.right <= field.right + 1
      return `${inside}:${Math.round(box.left)}`
    })
    const settled = state.startsWith('true') && state === last
    last = state
    return settled
  }, { message: `${name} variable visible in ${scope}` }).toBe(true)
  const box = await span.boundingBox()
  if (!box) throw new Error(`no ${name} variable in ${scope}`)
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.move(box.x + box.width / 2 + 1, box.y + box.height / 2)
}

for (const [name, appearance] of [['Classic', DEFAULT_APPEARANCE], ['Desktop', DESKTOP_APP_STYLE]] as const) {
  test(`a long collection source and its Edit action fit in the variable card in ${name}`, async () => {
    const sandbox = createSandbox()
    const settingsFile = join(sandbox.userData, 'settings.json')
    writeFileSync(settingsFile, JSON.stringify({ ...JSON.parse(readFileSync(settingsFile, 'utf8')), appearance }))
    const { app, page } = await launchApp(sandbox)
    try {
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1024, height: 728 }))
      const collectionName = 'Microtec BusinessOwners - email sign-in, sign-up and online provisioning'
      await useFakeHttp(page)
      await page.evaluate(async (name) => {
        const http = (window as unknown as { __dawshaHttpFake: HttpApi }).__dawshaHttpFake
        const { requests, ...collection } = (await http.load(null)).collections[0]
        await http.saveCollection(null, {
          ...collection,
          name,
          variables: [{ key: 'serviceHost', value: 'https://example.test', enabled: true }]
        })
        await http.saveRequest(null, collection.id, 'fld-stock', { ...requests['req-list'], url: '{{serviceHost}}/stock' })
      }, collectionName)
      await page.locator('#http-button').click()
      await page.locator('.hx-tree .hx-node', { hasText: 'List stock' }).click()
      await hoverVar(page, '.hx-url', 'serviceHost')
      const card = page.locator('.hx-varcard')
      await expect(card).toBeVisible()
      const overflow = () => card.evaluate((el) => {
        const cardBox = el.getBoundingClientRect()
        return [...el.querySelectorAll('*')].filter((child) => {
          const box = child.getBoundingClientRect()
          return box.width > 0 && box.height > 0 && (
            box.left < cardBox.left - 1 || box.right > cardBox.right + 1 ||
            box.top < cardBox.top - 1 || box.bottom > cardBox.bottom + 1
          )
        }).map((child) => child.outerHTML.slice(0, 100))
      })
      await expect.poll(overflow).toEqual([])
      expect((await card.boundingBox())!.width).toBeLessThanOrEqual(360)
      const source = card.locator('.hx-vc-scope')
      const edit = card.getByRole('button', { name: 'Edit serviceHost' })
      await expect(source).toHaveAttribute('title', `From the ${collectionName} collection`)
      const [sourceBox, editBox] = await Promise.all([source.boundingBox(), edit.boundingBox()])
      expect(editBox!.y).toBeGreaterThanOrEqual(sourceBox!.y + sourceBox!.height)

      await edit.click()
      await expect(card.getByLabel('Value of serviceHost')).toHaveValue('https://example.test')
      await expect.poll(overflow).toEqual([])
    } finally {
      await closeApp(app)
    }
  })
}

test('variables in the URL are coloured, and the hover card edits a value or adds a missing one', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await useFakeHttp(page)
    await openHttp(page)
    await page.locator('.hx-tree .hx-node', { hasText: 'List stock' }).click()
    await expect(page.locator('#hx-url')).toHaveValue(/^\{\{baseUrl\}\}/)
    await expect(page.locator('.hx-url .hx-v[data-var="baseUrl"]')).not.toHaveClass(/unset/)

    await hoverVar(page, '.hx-url', 'baseUrl')
    const card = page.locator('.hx-varcard')
    await expect(card).toContainText('https://localhost:2007')
    await expect(card).toContainText('From the local environment')
    await card.locator('#hx-vc-edit').click()
    await card.getByLabel('Value of baseUrl').fill('https://localhost:9999')
    await page.keyboard.press('Enter')
    await expect(card).toHaveCount(0)
    await hoverVar(page, '.hx-url', 'baseUrl')
    await expect(page.locator('.hx-varcard')).toContainText('https://localhost:9999')
    await page.keyboard.press('Escape')

    await page.locator('#hx-url').fill('{{newHost}}/ping')
    await expect(page.locator('.hx-url .hx-v.unset[data-var="newHost"]')).toBeVisible()
    await hoverVar(page, '.hx-url', 'newHost')
    await expect(page.locator('.hx-varcard')).toContainText('Not defined')
    await page.locator('#hx-vc-add').click()
    await page.getByLabel('Value of newHost').fill('https://added.test')
    await page.keyboard.press('Enter')
    await expect(page.locator('.hx-varcard')).toHaveCount(0)
    await expect(page.locator('.hx-url .hx-v[data-var="newHost"]')).not.toHaveClass(/unset/)

    await page.locator('#hx-url').fill('{{baseUrl}}/{{token}}')
    await hoverVar(page, '.hx-url', 'token')
    await expect(page.locator('.hx-varcard')).toContainText('••••••••')
    await expect(page.locator('.hx-varcard')).not.toContainText('eyJhbGciOiJSUzI1NiIs')
    await page.keyboard.press('Escape')

    await page.locator('#hx-url').click()
    await page.keyboard.type('x')
    await page.locator('.hx-tree .hx-node', { hasText: 'Purchase SMS' }).click()
    await expect(page.locator('.hx-rtab.on')).toContainText('Purchase SMS')
    await page.locator('[data-req-tab="headers"]').click()
    await hoverVar(page, '.hx-kv', 'tenant')
    await expect(page.locator('.hx-varcard')).toContainText('demo')
    await page.keyboard.press('Escape')
    await page.locator('[data-req-tab="body"]').click()
    await hxBody(page).content.first().fill('{"a":"{{tenant}}","b":"{{missing}}"}')
    await expect(hxBody(page).variables).toHaveCount(2)
    await expect(hxBody(page).unsetVariables).toHaveText('{{missing}}')
    await hxBody(page).unsetVariables.hover()
    await expect(page.locator('.hx-varcard')).toContainText('Not defined')
    await page.keyboard.press('Escape')

    await page.locator('[data-rail="envs"]').click()
    await page.locator('[data-env="env-local"]').click()
    await expect(page.locator('.hx-kv.env input[aria-label="Variable name"]').last()).toHaveValue('newHost')
  } finally {
    await closeApp(app)
  }
})

test('variables in the Authorization fields and the Environments table are coloured and open the hover card', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    // The CI screen size, where long values scroll inside their fields.
    await app.evaluate(({ BrowserWindow }) => { BrowserWindow.getAllWindows()[0].setBounds({ x: 0, y: 0, width: 1024, height: 728 }) })
    await useFakeHttp(page)
    await openHttp(page)
    await page.locator('.hx-tree .hx-node', { hasText: 'List stock' }).click()
    await page.locator('[data-req-tab="auth"]').click()
    await page.locator('[aria-label^="Auth type:"]').click()
    await page.getByRole('menuitem', { name: 'Bearer token' }).click()
    const token = page.locator('.hx-form').getByLabel('Token', { exact: true })
    await token.fill('{{token}}')
    await expect(page.locator('.hx-form .hx-v[data-var="token"]')).not.toHaveClass(/unset/)
    await hoverVar(page, '.hx-form', 'token')
    await expect(page.locator('.hx-varcard')).toContainText('••••••••')
    await expect(page.locator('.hx-varcard')).not.toContainText('eyJhbGciOiJSUzI1NiIs')
    await page.keyboard.press('Escape')

    await token.fill('{{authKey}}')
    await expect(page.locator('.hx-form .hx-v.unset[data-var="authKey"]')).toBeVisible()
    await hoverVar(page, '.hx-form', 'authKey')
    await expect(page.locator('.hx-varcard')).toContainText('Not defined')
    await page.locator('#hx-vc-add').click()
    await page.getByLabel('Value of authKey').fill('key-123')
    await page.keyboard.press('Enter')
    await expect(page.locator('.hx-varcard')).toHaveCount(0)
    await expect(page.locator('.hx-form .hx-v[data-var="authKey"]')).not.toHaveClass(/unset/)

    await page.locator('[data-rail="envs"]').click()
    await page.locator('[data-env="env-dev"]').click()
    await expect(page.locator('.hx-env-page .hx-page-head h2')).toHaveText('dev')
    const env = page.locator('.hx-env-page')
    await expect(env.locator('input[type="password"]').first()).toBeVisible()
    await expect(env.locator('.hx-vf input[type="password"]')).toHaveCount(0)
    await env.getByLabel('Shared value').nth(2).fill('{{tenant}}/{{region}}/{{token}}')
    await expect(env.locator('.hx-v[data-var="tenant"]').first()).not.toHaveClass(/unset/)
    await expect(env.locator('.hx-v.unset[data-var="region"]').first()).toBeVisible()

    await hoverVar(page, '.hx-env-page', 'token')
    await expect(page.locator('.hx-varcard')).toContainText('••••••••')
    await expect(page.locator('.hx-varcard')).not.toContainText('eyJhbGciOiJSUzI1NiIs')
    await page.keyboard.press('Escape')

    // In a narrow window the field is scrolled to its end after typing; bring the start into view first.
    await env.getByLabel('Shared value').nth(2).press('Home')
    await hoverVar(page, '.hx-env-page', 'tenant')
    const card = page.locator('.hx-varcard')
    await expect(card).toContainText('demo')
    await expect(card).toContainText('From the dev environment')
    await card.locator('#hx-vc-edit').click()
    await card.getByLabel('Value of tenant').fill('acme')
    await page.keyboard.press('Enter')
    await expect(card).toHaveCount(0)
    await expect(env.getByLabel('Current value').nth(1)).toHaveValue('acme')

    await hoverVar(page, '.hx-env-page', 'region')
    await expect(page.locator('.hx-varcard')).toContainText('Not defined')
    await expect(page.locator('#hx-vc-add')).toContainText('Add to dev')
    await page.locator('#hx-vc-add').click()
    await page.getByLabel('Value of region').fill('eu')
    await page.keyboard.press('Enter')
    await expect(page.locator('.hx-varcard')).toHaveCount(0)
    await expect(env.locator('.hx-v[data-var="region"]').first()).not.toHaveClass(/unset/)
    await expect(env.locator('input[aria-label="Variable name"]').last()).toHaveValue('region')
  } finally {
    await closeApp(app)
  }
})
