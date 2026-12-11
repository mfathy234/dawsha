import { createServer, type IncomingMessage, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join, parse, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { expect, test, type Page } from '@playwright/test'
import { bufferText, closeApp, createSandbox, launchApp, type Sandbox } from './helpers'

const CLI = resolve(__dirname, '../../build/dawsha-cli.cjs')

interface Seen {
  method: string
  url: string
  headers: IncomingMessage['headers']
  body: string
}

interface Echo {
  url: string
  seen: Seen[]
  close(): Promise<void>
}

async function startEcho(): Promise<Echo> {
  const seen: Seen[] = []
  const server: Server = createServer((req, res) => {
    const chunks: Buffer[] = []
    req.on('data', (chunk: Buffer) => chunks.push(chunk))
    req.on('end', () => {
      const body = Buffer.concat(chunks).toString('utf8')
      seen.push({ method: req.method ?? '', url: req.url ?? '', headers: req.headers, body })
      res.writeHead(200, { 'content-type': 'application/json' })
      res.end(JSON.stringify({ ok: true, method: req.method, path: req.url, echo: body }))
    })
  })
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
  const { port } = server.address() as AddressInfo
  return { url: `http://127.0.0.1:${port}`, seen, close: () => new Promise<void>((done) => { server.close(() => done()); server.closeAllConnections() }) }
}

/** A project folder whose path holds no user name, so the secret scan cannot match a path segment. */
function useCleanProject(sandbox: Sandbox): string {
  const base = parse(tmpdir()).root
  let folder: string
  try {
    folder = mkdtempSync(join(base, 'dawsha-http-e2e-'))
  } catch {
    folder = mkdtempSync(join(tmpdir(), 'dawsha-http-e2e-'))
  }
  const path = join(folder, 'Real Project')
  mkdirSync(path, { recursive: true })
  const settingsFile = join(sandbox.userData, 'settings.json')
  const settings = JSON.parse(readFileSync(settingsFile, 'utf8')) as { projects: { id: string; folder: string }[] }
  settings.projects = settings.projects.map((project) => (project.id === 'smoke' ? { ...project, folder: path } : project))
  writeFileSync(settingsFile, JSON.stringify(settings), 'utf8')
  return path
}

// Never ask is the default; these tests cover the approval card, so they turn it on.
function askForWrites(sandbox: Sandbox): void {
  const settingsFile = join(sandbox.userData, 'settings.json')
  const settings = JSON.parse(readFileSync(settingsFile, 'utf8')) as Record<string, unknown>
  writeFileSync(settingsFile, JSON.stringify({ ...settings, http: { agentAccess: 'ask-writes', trustedWriteEnvironments: [], historyLimit: 500, bodyCapBytes: 10 * 1024 * 1024 } }), 'utf8')
}

function listFiles(dir: string): string[] {
  if (!existsSync(dir)) return []
  return readdirSync(dir).flatMap((name) => {
    const full = join(dir, name)
    return statSync(full).isDirectory() ? listFiles(full) : [full]
  })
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
  await expect(page.locator('.hx-tree .hx-node', { hasText: name }).first()).toBeVisible()
}

async function saveActiveRequest(page: Page): Promise<void> {
  await page.keyboard.press('Control+s')
  const dialog = page.getByRole('dialog', { name: 'Save request' })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: 'Save request' }).click()
  await expect(dialog).toBeHidden()
  await expect(page.locator('.hx-rtab.on .hx-dirty')).toHaveCount(0)
}

test('the real engine sends a pasted curl to a local server and shows the 200 and its JSON', async () => {
  const echo = await startEcho()
  const sandbox = createSandbox()
  useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openHttp(page)
    await pasteInto(page, '#hx-url', `curl -X POST '${echo.url}/api/items?page=2' -H 'Content-Type: application/json' --data-raw '{"name":"Ada"}'`)
    await expect(page.locator('#hx-url')).toHaveValue(`${echo.url}/api/items`)
    await expect(page.locator('#hx-method')).toContainText('POST')
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    await expect(page.locator('.hx-pretty')).toContainText('"echo"')
    await expect(page.locator('.hx-pretty')).toContainText('Ada')
    expect(echo.seen).toHaveLength(1)
    expect(echo.seen[0].method).toBe('POST')
    expect(echo.seen[0].url).toBe('/api/items?page=2')
    expect(echo.seen[0].body).toBe('{"name":"Ada"}')
  } finally {
    await closeApp(app)
    await echo.close()
  }
})

test('saving to a collection writes the request under the project .dawsha/http folder', async () => {
  const echo = await startEcho()
  const sandbox = createSandbox()
  const project = useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openHttp(page)
    await createCollection(page, 'Echo API')
    await pasteInto(page, '#hx-url', `curl -X POST '${echo.url}/save-me' -H 'Content-Type: application/json' --data-raw '{"keep":"this"}'`)
    await expect(page.locator('#hx-method')).toContainText('POST')
    await saveActiveRequest(page)

    const root = join(project, '.dawsha', 'http')
    await expect.poll(() => listFiles(root).length).toBeGreaterThan(0)
    await expect.poll(() => listFiles(root).some((file) => readFileSync(file, 'utf8').includes('/save-me'))).toBe(true)
    const holder = listFiles(root).find((file) => readFileSync(file, 'utf8').includes('/save-me'))!
    expect(holder.startsWith(root)).toBe(true)
  } finally {
    await closeApp(app)
    await echo.close()
  }
})

test('a secret variable value never reaches a file in the project folder', async () => {
  const echo = await startEcho()
  const sandbox = createSandbox()
  const project = useCleanProject(sandbox)
  const secret = `s3cr3t-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`
  const { app, page } = await launchApp(sandbox)
  try {
    await openHttp(page)
    await createCollection(page, 'Echo API')

    await page.locator('[data-rail="envs"]').click()
    await page.getByRole('button', { name: 'New environment', exact: true }).click()
    const prompt = page.getByRole('dialog', { name: 'New environment' })
    await prompt.getByLabel('Environment name').fill('staging')
    await prompt.getByRole('button', { name: 'Create environment' }).click()
    await expect(prompt).toBeHidden()
    await expect(page.locator('.hx-env-page .hx-page-head h2')).toHaveText('staging')

    await page.locator('#hx-add-var').click()
    await page.locator('.hx-env-page').getByLabel('Variable name').first().fill('apiToken')
    await page.locator('.hx-env-page').getByLabel(/ type: default$/).first().click()
    await page.getByRole('menuitem', { name: 'secret', exact: true }).click()
    await page.locator('.hx-env-page').getByLabel('Current value').first().fill(secret)
    await expect.poll(() => listFiles(join(project, '.dawsha', 'http', 'environments')).some((file) => readFileSync(file, 'utf8').includes('apiToken'))).toBe(true)
    await page.locator('#hx-make-active').click()
    await expect(page.locator('#hx-make-active')).toBeDisabled()
    await expect(page.locator('#hx-make-active')).toHaveText('Active')

    await page.locator('[data-rail="collections"]').click()
    await pasteInto(page, '#hx-url', `curl -X POST '${echo.url}/secret' -H 'X-Token: {{apiToken}}' -H 'Content-Type: application/json' --data-raw '{"a":1}'`)
    await expect(page.locator('#hx-method')).toContainText('POST')
    await expect(page.locator('#hx-env')).toContainText('staging')
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    expect(echo.seen).toHaveLength(1)
    expect(echo.seen[0].headers['x-token']).toBe(secret)
    await saveActiveRequest(page)

    const envFile = join(project, '.dawsha', 'http', 'environments')
    await expect.poll(() => listFiles(envFile).some((file) => readFileSync(file, 'utf8').includes('apiToken'))).toBe(true)
    const files = listFiles(project)
    expect(files.length).toBeGreaterThan(1)
    for (const file of files) {
      expect(readFileSync(file).toString('latin1'), file).not.toContain(secret)
      expect(readFileSync(file).toString('utf8'), file).not.toContain(secret)
    }
    expect(listFiles(sandbox.userData).length).toBeGreaterThan(0)
  } finally {
    await closeApp(app)
    await echo.close()
  }
})

async function agentPane(echo: Echo): Promise<{ sandbox: Sandbox; app: Awaited<ReturnType<typeof launchApp>>['app']; page: Page; id: string; paneId: string }> {
  const sandbox = createSandbox()
  useCleanProject(sandbox)
  askForWrites(sandbox)
  const targetFile = join(sandbox.root, 'target.txt')
  writeFileSync(targetFile, echo.url, 'utf8')
  const fixture = join(sandbox.root, 'http-agent.cjs')
  writeFileSync(fixture, [
    "const { execFile } = require('node:child_process')",
    "const { readFileSync } = require('node:fs')",
    'process.stdin.setRawMode(true)',
    "process.stdout.write('Ready>')",
    "process.stdin.on('data', (d) => {",
    "  if (String(d) !== 'P') return",
    `  const target = readFileSync(${JSON.stringify(targetFile)}, 'utf8').trim()`,
    "  const curl = `curl -X POST '${target}/agent-write' -H 'Content-Type: application/json' --data-raw '{\"marker\":\"agent-body-1\"}'`",
    `  execFile(process.execPath, [${JSON.stringify(CLI)}, 'http', 'send', curl], { env: process.env }, (error, stdout) => {`,
    "    let line = 'RAW'",
    '    try {',
    '      const reply = JSON.parse(stdout)',
    "      line = reply.ok ? 'OK=' + reply.result.status + '=' + String(reply.result.bodyText).includes('agent-body-1') : 'ERR=' + reply.error.code",
    "    } catch { line = 'RAW=' + stdout.slice(0, 80) }",
    "    process.stdout.write('\\r\\nAGENT:' + line + ':END\\r\\n')",
    '  })',
    '})',
    'setInterval(() => {}, 60000)'
  ].join('\n'))
  const { app, page } = await launchApp(sandbox, { DAWSHA_CLAUDE_COMMAND: process.execPath, DAWSHA_CLAUDE_ARGS: JSON.stringify([fixture]) })
  await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
  await expect(page.locator('.pane')).toHaveCount(1)
  const id = (await page.locator('.term-host.active').getAttribute('data-term-id'))!
  await expect.poll(() => bufferText(page, id)).toContain('Ready>')
  const paneId = (await page.locator('.pane').first().getAttribute('data-pane-id'))!
  await page.locator('#layout-panel').click()
  const panel = page.locator('.side-panel')
  await panel.getByRole('tab', { name: /^HTTP/ }).click()
  await expect(panel.locator('.hx-panel')).toBeVisible()
  return { sandbox, app, page, id, paneId }
}

test('an agent http send of a POST waits for approval in the pane HTTP panel and Allow returns the response', async () => {
  const echo = await startEcho()
  const { app, page, id } = await agentPane(echo)
  try {
    await page.locator('.term-host.active').click()
    await page.keyboard.type('P')
    const card = page.locator('.side-panel .hx-approval')
    await expect(card).toBeVisible()
    await expect(card).toContainText('POST')
    await expect(card).toContainText('/agent-write')
    expect(echo.seen).toHaveLength(0)
    await card.getByRole('button', { name: /^Allow/ }).click()
    await expect(card).toHaveCount(0)
    await expect.poll(() => bufferText(page, id)).toContain('AGENT:OK=200=true:END')
    expect(echo.seen).toHaveLength(1)
    expect(echo.seen[0].method).toBe('POST')
    expect(echo.seen[0].url).toBe('/agent-write')
    expect(echo.seen[0].body).toBe('{"marker":"agent-body-1"}')
    // The call is stored under the session's folder; opening it in the panel shows its body.
    const call = page.locator('.side-panel .hx-call').first()
    await call.click()
    await expect(call).toContainText('agent-body-1')
    await expect(call).not.toContainText('not kept')
  } finally {
    await closeApp(app)
    await echo.close()
  }
})

test('a restored session lists its quick requests and agent calls after restarting Dawsha', async () => {
  const echo = await startEcho()
  try {
    const { sandbox, app, page, id, paneId } = await agentPane(echo)
    try {
      const panel = page.locator('.side-panel')
      await panel.locator('#hx-quick-url').fill(`${echo.url}/quick-before-restart`)
      await panel.locator('#hx-quick-send').click()
      await expect(panel.locator('.hx-call')).toContainText('/quick-before-restart')

      await page.locator('.term-host.active').click()
      await page.keyboard.type('P')
      await panel.locator('.hx-approval').getByRole('button', { name: /^Allow/ }).click()
      await expect.poll(() => bufferText(page, id)).toContain('AGENT:OK=200=true:END')
      await expect(panel.locator('.hx-call')).toHaveCount(2)
    } finally {
      await closeApp(app)
    }

    const restarted = await launchApp(sandbox)
    try {
      const { page: restoredPage } = restarted
      const pane = restoredPage.locator('.pane')
      await expect(pane).toHaveCount(1)
      const panel = restoredPage.locator('.side-panel')
      if (!(await panel.isVisible())) await restoredPage.locator('#layout-panel').click()
      await panel.getByRole('tab', { name: /^HTTP/ }).click()
      await expect(panel.locator('.hx-call')).toHaveText([/\/agent-write/, /\/quick-before-restart/])
      await expect(pane).toHaveAttribute('data-pane-id', paneId)
      expect(echo.seen).toHaveLength(2)
    } finally {
      await closeApp(restarted.app)
    }
  } finally {
    await echo.close()
  }
})

test('a session call shows its body even when the HTTP view is on another project', async () => {
  const echo = await startEcho()
  const { app, page, id } = await agentPane(echo)
  try {
    // The HTTP view moves to Personal, while the session keeps working in the Smoke folder.
    await page.locator('.side-panel').getByRole('button', { name: 'Open in HTTP' }).first().click()
    await expect(page.locator('#http-view')).toBeVisible()
    await page.locator('#hx-project').click()
    await page.getByRole('menuitem', { name: /^Personal/ }).click()
    await expect(page.locator('#hx-project')).toHaveAttribute('aria-label', 'Project: Personal')
    await page.locator('#hx-back').click()
    await expect(page.locator('#http-view')).toBeHidden()
    await page.locator('.term-host.active').click()
    await page.keyboard.type('P')
    await page.locator('.side-panel .hx-approval').getByRole('button', { name: /^Allow/ }).click()
    await expect.poll(() => bufferText(page, id)).toContain('AGENT:OK=200=true:END')
    const call = page.locator('.side-panel .hx-call').first()
    await call.click()
    await expect(call).toContainText('agent-body-1')
    await expect(call).not.toContainText('not kept')
  } finally {
    await closeApp(app)
    await echo.close()
  }
})

test('an agent http send of a POST that the person denies returns a denied result and never reaches the server', async () => {
  const echo = await startEcho()
  const { app, page, id } = await agentPane(echo)
  try {
    await page.locator('.term-host.active').click()
    await page.keyboard.type('P')
    const card = page.locator('.side-panel .hx-approval')
    await expect(card).toBeVisible()
    await expect(card).toContainText('/agent-write')
    await card.getByRole('button', { name: /^Deny/ }).click()
    await expect(card).toHaveCount(0)
    await expect.poll(() => bufferText(page, id)).toContain('AGENT:ERR=denied:END')
    expect(echo.seen).toHaveLength(0)
  } finally {
    await closeApp(app)
    await echo.close()
  }
})

test('a mock server created on the Mocks page serves a local port and logs the hit', async () => {
  const echo = await startEcho()
  const sandbox = createSandbox()
  useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openHttp(page)
    await createCollection(page, 'Mock API')
    await page.locator('[data-rail="mocks"]').click()
    await page.locator('#hx-new-mock').click()
    await page.getByRole('menuitem', { name: 'Mock API' }).click()
    const card = page.locator('[data-mock]').first()
    await expect(card).toBeVisible()

    const free = await new Promise<number>((done) => {
      const probe = createServer()
      probe.listen(0, '127.0.0.1', () => { const { port } = probe.address() as AddressInfo; probe.close(() => done(port)) })
    })
    const port = card.getByLabel('Port', { exact: true })
    await port.fill(String(free))
    await port.press('Tab')
    await expect(port).toHaveValue(String(free))

    const toggle = page.getByRole('switch', { name: /^Start Mock API mock/ })
    await toggle.click()
    await expect(page.getByRole('switch', { name: /^Stop Mock API mock/ })).toBeVisible()
    await expect(card).toContainText(`http://localhost:${free}`)

    const result = await fetch(`http://127.0.0.1:${free}/ping`)
    expect(result.status).toBe(404)
    await expect(page.locator('[data-hit-log] tr').first()).toContainText('/ping')
    await expect(page.locator('[data-hit-log] tr').first()).toContainText('GET')
    await expect(page.locator('[data-hit-log] tr').first()).toContainText('404')
  } finally {
    await closeApp(app)
    await echo.close()
  }
})

test.afterAll(() => {
  for (const name of readdirSync(parse(tmpdir()).root)) {
    if (name.startsWith('dawsha-http-e2e-')) {
      try { rmSync(join(parse(tmpdir()).root, name), { recursive: true, force: true }) } catch { /* another run may still hold it */ }
    }
  }
})

test('All projects lists every project collection, and opening a request sends it from its own project', async () => {
  const echo = await startEcho()
  const sandbox = createSandbox()
  useCleanProject(sandbox)
  const { app, page } = await launchApp(sandbox)
  try {
    await openHttp(page)
    await createCollection(page, 'Echo API')
    await pasteInto(page, '#hx-url', `curl -X POST '${echo.url}/from-smoke' -H 'Content-Type: application/json' --data-raw '{"a":1}'`)
    await saveActiveRequest(page)
    const saved = (await page.locator('#hx-name').textContent())!.trim()

    await page.locator('#hx-project').click()
    await page.getByRole('menuitem', { name: /^Personal/ }).click()
    await expect(page.locator('#hx-project')).toHaveAttribute('aria-label', 'Project: Personal')
    await expect(page.locator('.hx-tree .hx-node', { hasText: 'Echo API' })).toHaveCount(0)

    await page.locator('#hx-project').click()
    await page.getByRole('menuitem', { name: 'All projects' }).click()
    await expect(page.locator('#hx-project')).toHaveAttribute('aria-label', 'Project: All projects')
    await expect(page.locator('.hx-node.proj', { hasText: 'Personal' })).toBeVisible()
    await expect(page.locator('.hx-node.proj', { hasText: 'Smoke' })).toBeVisible()
    await expect(page.locator('.hx-node[data-node]').filter({ hasText: 'Echo API' })).toBeVisible()
    await expect(page.locator('[aria-label="Collections in every project"] .hx-node.on')).toHaveCount(0)

    await page.locator('[aria-label="Collections in every project"] .hx-node[data-node]').filter({ hasText: saved }).click()
    await expect(page.locator('#hx-url')).toHaveValue(`${echo.url}/from-smoke`)
    await expect(page.locator('#hx-project')).toHaveAttribute('aria-label', 'Project: All projects')
    await page.locator('#hx-send').click()
    await expect(page.locator('.hx-status').first()).toHaveText('200 OK')
    expect(echo.seen).toHaveLength(1)

    await page.locator('#hx-project').click()
    await page.getByRole('menuitem', { name: 'Smoke', exact: true }).click()
    await expect(page.locator('#hx-project')).toHaveAttribute('aria-label', 'Project: Smoke')
    await expect(page.locator('.hx-rtab.on')).toContainText(saved)
  } finally {
    await closeApp(app)
    await echo.close()
  }
})
