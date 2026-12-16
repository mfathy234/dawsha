import { createServer, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join, parse } from 'node:path'
import { tmpdir } from 'node:os'
import { expect, test, type Page } from '@playwright/test'
import { closeApp, createSandbox, launchApp, type Sandbox } from './helpers'
import { codeMirrorEditor } from './support/editorPage'

const b64 = (value: unknown): string => Buffer.from(JSON.stringify(value)).toString('base64url')
const jwt = (payload: object): string => `${b64({ alg: 'HS256', typ: 'JWT' })}.${b64(payload)}.sig`
const NOW = Math.floor(Date.now() / 1000)

interface Echo { url: string; close(): Promise<void> }

async function startEcho(): Promise<Echo> {
  const server: Server = createServer((req, res) => {
    const chunks: Buffer[] = []
    req.on('data', (chunk: Buffer) => chunks.push(chunk))
    req.on('end', () => {
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ access_token: jwt({ sub: 'from-response', exp: NOW + 7200 }), n: 1 }))
    })
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  const { port } = server.address() as AddressInfo
  return { url: `http://127.0.0.1:${port}`, close: () => new Promise<void>((done) => { server.close(() => done()); server.closeAllConnections() }) }
}

function useCleanProject(sandbox: Sandbox): string {
  const base = parse(tmpdir()).root
  let folder: string
  try { folder = mkdtempSync(join(base, 'dawsha-http-e2e-')) } catch { folder = mkdtempSync(join(tmpdir(), 'dawsha-http-e2e-')) }
  const path = join(folder, 'Real Project')
  mkdirSync(path, { recursive: true })
  const file = join(sandbox.userData, 'settings.json')
  const settings = JSON.parse(readFileSync(file, 'utf8')) as { projects: { id: string; folder: string }[] }
  settings.projects = settings.projects.map((project) => (project.id === 'smoke' ? { ...project, folder: path } : project))
  writeFileSync(file, JSON.stringify(settings), 'utf8')
  return folder
}

async function openHttp(page: Page): Promise<void> {
  await page.locator('#http-button').click()
  await expect(page.locator('#http-view')).toBeVisible()
  await expect(page.locator('#hx-url')).toBeVisible()
  await page.locator('#hx-project').click()
  await page.getByRole('menuitem', { name: 'Smoke', exact: true }).click()
  await expect(page.locator('#hx-project')).toHaveAttribute('aria-label', 'Project: Smoke')
}

async function pasteInto(page: Page, selector: string, text: string): Promise<void> {
  await page.locator(selector).focus()
  await page.evaluate(([target, value]) => {
    const data = new DataTransfer()
    data.setData('text', value)
    document.querySelector(target)!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  }, [selector, text])
}

async function createCollection(page: Page, name: string): Promise<void> {
  await page.locator('button.hx-icon[aria-label="New collection"]').click()
  const dialog = page.getByRole('dialog', { name: 'New collection' })
  await dialog.getByLabel('Collection name').fill(name)
  await dialog.getByRole('button', { name: 'Create collection' }).click()
  await expect(dialog).toBeHidden()
}

const toolEditor = (page: Page, side: 'original' | 'modified') => codeMirrorEditor(page, page.locator(`.hx-tool-editor[data-side="${side}"]`))

async function setText(page: Page, side: 'original' | 'modified', text: string): Promise<void> {
  const editor = toolEditor(page, side).content
  await editor.click()
  await page.keyboard.press('Control+a')
  await page.keyboard.insertText(text)
}

test('the JWT decoder shows header, payload and times, verifies only with a key, and decodes the request and response tokens', async () => {
  test.setTimeout(120_000)
  const echo = await startEcho()
  const sandbox = createSandbox()
  const root = useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await openHttp(page)
    await page.locator('#tools-button').click()
    await page.locator('[data-rail="jwt"]').click()
    const expired = jwt({ sub: 'maya', role: 'dev', exp: NOW - 3600, iat: NOW - 7200 })
    await page.locator('#hx-jwt-input').fill(`Bearer ${expired}`)
    await expect(page.locator('#hx-jwt-state')).toHaveAttribute('data-state', 'expired')
    await expect(page.locator('#hx-jwt-state')).toContainText('Expired 1 hour ago')
    await expect(page.locator('[data-part="header"]')).toContainText('"alg": "HS256"')
    await expect(page.locator('[data-part="payload"]')).toContainText('"sub": "maya"')
    await expect(page.locator('[data-claim="exp"]')).toContainText('(1 hour ago)')
    await expect(page.locator('[data-claim="iat"]')).toBeVisible()

    await page.locator('#hx-jwt-input').fill(jwt({ sub: 'x', exp: NOW + 7200 }))
    await expect(page.locator('#hx-jwt-state')).toHaveAttribute('data-state', 'valid')

    await page.locator('#hx-jwt-input').fill('not.a.token')
    await expect(page.locator('#hx-jwt-error')).toContainText('base64url JSON')
    await expect(page.locator('#hx-jwt-verify')).toBeHidden()

    const signed = await page.evaluate(async (payload) => {
      const enc = (value: unknown): string => btoa(JSON.stringify(value)).replace(/=+$/, '').replace(/\+/g, '-').replace(/\//g, '_')
      const input = `${enc({ alg: 'HS256', typ: 'JWT' })}.${enc(payload)}`
      const key = await crypto.subtle.importKey('raw', new TextEncoder().encode('s3cret'), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign'])
      const signature = new Uint8Array(await crypto.subtle.sign('HMAC', key, new TextEncoder().encode(input)))
      return `${input}.${btoa(String.fromCharCode(...signature)).replace(/=+$/, '').replace(/\+/g, '-').replace(/\//g, '_')}`
    }, { sub: 'signed', exp: NOW + 600 })
    await page.locator('#hx-jwt-input').fill(signed)
    await expect(page.locator('#hx-jwt-verify')).toBeVisible()
    await expect(page.locator('#hx-jwt-verdict')).toHaveText('')
    await page.locator('#hx-jwt-verify-run').click()
    await expect(page.locator('#hx-jwt-verdict')).toContainText('Enter a secret or public key')
    await page.locator('#hx-jwt-key').fill('wrong')
    await page.locator('#hx-jwt-verify-run').click()
    await expect(page.locator('#hx-jwt-verdict')).toHaveAttribute('data-result', 'invalid')
    await page.locator('#hx-jwt-key').fill('s3cret')
    await page.locator('#hx-jwt-verify-run').click()
    await expect(page.locator('#hx-jwt-verdict')).toHaveAttribute('data-result', 'valid')

    await page.locator('#http-button').click()
    await createCollection(page, 'Tokens')
    const sent = jwt({ sub: 'from-request', exp: NOW + 3600 })
    await pasteInto(page, '#hx-url', `curl -X POST '${echo.url}/token' -H 'Authorization: Bearer ${sent}'`)
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await page.locator('#tools-button').click()
    await page.locator('[data-rail="jwt"]').click()
    await page.locator('#hx-jwt-clear').click()
    await page.locator('#hx-jwt-from-response').click()
    await expect(page.locator('[data-part="payload"]')).toContainText('"sub": "from-response"')
    await page.locator('#hx-jwt-clear').click()
    await page.locator('#hx-jwt-from-request').click()
    await expect(page.locator('#hx-jwt-input')).toHaveValue('')

    await page.locator('#http-button').click()
    await page.locator('[data-req-tab="auth"]').click()
    await page.locator('button[aria-label^="Auth type"]').click()
    await page.getByRole('menuitem', { name: /Bearer/ }).click()
    await page.locator('.hx-ws-page').getByLabel('Token', { exact: true }).fill(sent)
    await page.locator('#tools-button').click()
    await page.locator('[data-rail="jwt"]').click()
    await page.locator('#hx-jwt-from-request').click()
    await expect(page.locator('[data-part="payload"]')).toContainText('"sub": "from-request"')
  } finally {
    await closeApp(app)
    await echo.close()
    rmSync(root, { recursive: true, force: true })
  }
})

test('the JSON tools format, minify, show line and column errors, diff two documents and compare with the last response', async () => {
  test.setTimeout(120_000)
  const echo = await startEcho()
  const sandbox = createSandbox()
  const root = useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await openHttp(page)
    await page.locator('#tools-button').click()
    await page.locator('[data-rail="json"]').click()
    await setText(page, 'original', '{"id":10482,"status":"Pending","total":79,"items":["Lamp","Desk mat"]}')
    await setText(page, 'modified', '{"id":10482,"status":"Paid","total":84,"items":["Lamp","Desk mat","Pen"]}')
    await page.locator('#hx-json-compare').click()
    await expect(page.locator('#hx-json-status')).toContainText('2 changed, 1 added')
    const rows = await page.evaluate(() => {
      const box = (selector: string): { top: number; left: number; width: number } => { const r = document.querySelector(selector)!.getBoundingClientRect(); return { top: r.top, left: r.left, width: r.width } }
      return [box('.hx-tool-editor[data-side="original"]'), box('.hx-tool-editor[data-side="modified"]')]
    })
    expect(rows[1].top).toBeGreaterThan(rows[0].top)
    expect(Math.abs(rows[1].left - rows[0].left)).toBeLessThan(2)
    expect(rows[0].width).toBeGreaterThan(400)
    await expect(page.locator('.hx-tool-diff-row[data-path="status"]')).toContainText('"Pending"')
    await expect(page.locator('.hx-tool-diff-row[data-path="status"]')).toContainText('"Paid"')
    await expect(page.locator('.hx-tool-diff-row[data-path="items[2]"]')).toHaveAttribute('data-kind', 'added')

    await page.locator('#hx-json-format').click()
    await expect(toolEditor(page, 'original').content).toContainText('"status": "Pending"')
    await page.locator('#hx-json-minify').click()
    await expect(toolEditor(page, 'original').content).toContainText('{"id":10482,"status":"Pending"')

    await setText(page, 'modified', '{\n  "a": 1,\n  "b": ,\n}')
    await expect(page.locator('.hx-tool-error[data-side="modified"]')).toContainText('Line 3, column 8')
    await page.locator('#hx-json-compare').click()
    await expect(page.locator('.hx-tool-error[data-side="modified"]')).toContainText('Line 3, column 8')

    await page.locator('#http-button').click()
    await createCollection(page, 'Json')
    await pasteInto(page, '#hx-url', `curl -X POST '${echo.url}/json'`)
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await page.locator('#tools-button').click()
    await page.locator('[data-rail="json"]').click()
    await setText(page, 'modified', '{"access_token":"x","n":0}')
    await page.locator('#hx-json-last').click()
    await expect(toolEditor(page, 'original').content).toContainText('access_token')
    await expect(toolEditor(page, 'original').firstLine()).toHaveText('{')
    await expect(page.locator('.hx-tool-diff-row[data-path="n"]')).toBeVisible()
  } finally {
    await closeApp(app)
    await echo.close()
    rmSync(root, { recursive: true, force: true })
  }
})

test('a large diff is cut at 5000 rows and scrolls without drawing every row', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const root = useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openHttp(page)
    await page.locator('#tools-button').click()
    await page.locator('[data-rail="json"]').click()
    await toolEditor(page, 'original').waitForReady()
    await page.locator('#hx-json-compare').waitFor()
    const big = await page.evaluate(() => {
      const a: Record<string, number> = {}
      const b: Record<string, number> = {}
      for (let i = 0; i < 6000; i++) { a[`k${i}`] = i; b[`k${i}`] = i + 1 }
      return [JSON.stringify(a), JSON.stringify(b)]
    })
    await setText(page, 'original', big[0])
    await setText(page, 'modified', big[1])
    await page.locator('#hx-json-compare').click()
    await expect(page.locator('#hx-json-status')).toContainText('Only the first 5000 differences are shown')
    await expect(page.locator('.hx-tool-diff[data-virtual="true"]')).toBeVisible()
    expect(await page.locator('.hx-tool-diff-row').count()).toBeLessThan(100)
  } finally {
    await closeApp(app)
    rmSync(root, { recursive: true, force: true })
  }
})

test('the Mocks page edits routes, serves them with the chosen status, and logs the calls', async () => {
  test.setTimeout(120_000)
  const sandbox = createSandbox()
  const root = useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await page.setViewportSize({ width: 1024, height: 728 })
    await openHttp(page)
    await createCollection(page, 'Orders API')
    await page.locator('[data-rail="mocks"]').click()
    await page.locator('#hx-new-mock').click()
    await page.getByRole('menuitem', { name: 'Orders API' }).click()
    const card = page.locator('[data-mock]').first()
    await expect(card).toBeVisible()
    await expect(card).toContainText('This collection has no routes yet')

    await page.locator('#hx-mock-add').click()
    await expect(card.locator('[data-route="GET /api/route-1"]')).toHaveAttribute('aria-pressed', 'true')
    await card.getByLabel('Route path').fill('/api/orders')
    await card.getByLabel('Route path').press('Tab')
    await expect(card.locator('[data-route="GET /api/orders"]')).toBeVisible()

    await page.locator('#hx-route-status').click()
    await page.getByRole('menuitem', { name: 'Status 201' }).click()
    await expect(page.locator('#hx-route-status')).toContainText('Status 201')
    await page.locator('#hx-mock-method').click()
    await page.getByRole('menuitem', { name: 'POST' }).click()
    await expect(card.locator('[data-route="POST /api/orders"]')).toBeVisible()
    await card.getByLabel('JSON response').fill('{ "created": true }')
    await card.getByLabel('JSON response').press('Tab')

    await page.locator('#hx-mock-add').click()
    await expect(card.locator('[data-route="GET /api/route-2"]')).toBeVisible()
    await card.getByLabel('Route path').fill('/api/health')
    await card.getByLabel('Route path').press('Tab')
    await expect(card.locator('[data-route="GET /api/health"]')).toBeVisible()

    await expect(page.locator('#hx-mock-send')).toBeDisabled()
    const free = await new Promise<number>((done) => {
      const probe = createServer()
      probe.listen(0, '127.0.0.1', () => { const { port } = probe.address() as AddressInfo; probe.close(() => done(port)) })
    })
    const port = card.getByLabel('Port', { exact: true })
    await port.fill(String(free))
    await port.press('Tab')
    await expect(port).toHaveValue(String(free))
    await page.getByRole('switch', { name: /^Start Orders API mock/ }).click()
    await expect(page.getByRole('switch', { name: /^Stop Orders API mock/ })).toBeVisible()

    const created = await fetch(`http://127.0.0.1:${free}/api/orders`, { method: 'POST' })
    expect(created.status).toBe(201)
    expect(await created.json()).toEqual({ created: true })
    await expect(page.locator('[data-hit-log] tr').first()).toContainText('/api/orders')
    await expect(page.locator('[data-hit-log] tr').first()).toContainText('201')

    await card.locator('[data-route="GET /api/health"]').click()
    await page.locator('#hx-mock-send').click()
    await expect(page.locator('#hx-mock-reply')).toContainText('200 in')
    await expect(page.locator('#hx-mock-reply')).toContainText('"ok": true')
    await expect(page.locator('[data-hit-log] tr').first()).toContainText('/api/health')

    await page.locator('[data-remove-route]').click()
    const dialog = page.getByRole('alertdialog')
    await expect(dialog).toContainText('GET /api/health')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(card.locator('[data-route="GET /api/health"]')).toBeVisible()
    await page.locator('[data-remove-route]').click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Remove GET /api/health' }).click()
    await expect(card.locator('[data-route="GET /api/health"]')).toHaveCount(0)
    expect((await fetch(`http://127.0.0.1:${free}/api/health`)).status).toBe(404)
  } finally {
    await closeApp(app)
    rmSync(root, { recursive: true, force: true })
  }
})
