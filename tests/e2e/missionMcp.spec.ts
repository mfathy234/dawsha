import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from './helpers'

const CLI = resolve(__dirname, '../../build/dawsha-cli.cjs')
const DOCUMENT = '# Docs\n- Update readme.md'

interface ToolReply { result?: { isError?: boolean; content: { text: string }[] }; error?: { message: string } }
interface Report {
  failure?: string
  tools: string[]
  draft: ToolReply
  list: ToolReply
  status: ToolReply
  id: string
  leakedToken: boolean
}

/**
 * A fake "Claude" that talks to `dawsha-cli --missions-mcp` from its own pane, with the pane's real credentials,
 * and writes the replies (never the credentials) to a report file.
 */
function fixtureSource(report: string): string {
  return `
const { spawn } = require('node:child_process')
const { writeFileSync, renameSync } = require('node:fs')
process.stdin.setRawMode(true)
process.stdout.write('Ready>')
setInterval(() => {}, 60000)

const child = spawn(process.execPath, [${JSON.stringify(CLI)}, '--missions-mcp'], { env: process.env, stdio: ['pipe', 'pipe', 'ignore'] })
const waiting = new Map()
let buffer = ''
let seen = ''
let next = 0
child.stdout.on('data', (chunk) => {
  buffer += chunk
  seen += chunk
  const lines = buffer.split('\\n')
  buffer = lines.pop()
  for (const line of lines.filter((l) => l.trim())) {
    const message = JSON.parse(line)
    waiting.get(message.id)?.(message)
  }
})
const send = (message) => child.stdin.write(JSON.stringify({ jsonrpc: '2.0', ...message }) + '\\n')
const request = (method, params) => new Promise((done, reject) => {
  const id = ++next
  const timer = setTimeout(() => reject(new Error('No answer to ' + method)), 20000)
  waiting.set(id, (message) => { clearTimeout(timer); done(message) })
  send({ id, method, params })
})
const call = (name, args) => request('tools/call', { name, arguments: args })

async function run() {
  await request('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'fixture', version: '1' } })
  send({ method: 'notifications/initialized' })
  const tools = (await request('tools/list', {})).result.tools.map((tool) => tool.name)
  const draft = await call('missions_draft', { document: ${JSON.stringify(DOCUMENT)} })
  const list = await call('missions_list', {})
  const id = (JSON.stringify(draft).match(/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}/) || [''])[0]
  const status = await call('missions_status', { id })
  return { tools, draft, list, status, id }
}

run()
  .catch((error) => ({ failure: error.message }))
  .then((result) => {
    const token = process.env.DAWSHA_PANE_TOKEN
    writeFileSync(${JSON.stringify(report + '.tmp')}, JSON.stringify({ ...result, leakedToken: !!token && seen.includes(token) }))
    renameSync(${JSON.stringify(report + '.tmp')}, ${JSON.stringify(report)})
    child.kill()
  })
`
}

const text = (reply: ToolReply): string => reply.result?.content.map((part) => part.text).join('\n') ?? ''

test('a Claude pane drafts, lists and reads a mission over MCP, and the draft stays unapproved', async () => {
  const sandbox = createSandbox({ settings: { missionAgentAccess: true } })
  const git = (...args: string[]) => execFileSync('git', args, { cwd: sandbox.projectFolder, windowsHide: true })
  git('init', '-q')
  writeFileSync(join(sandbox.projectFolder, 'readme.md'), 'Offline')
  git('add', 'readme.md')
  git('-c', 'user.name=Fixture', '-c', 'user.email=test@example.org', 'commit', '-qm', 'base')

  const report = join(sandbox.root, 'mission-mcp.json')
  const fixture = join(sandbox.root, 'mission-agent.cjs')
  writeFileSync(fixture, fixtureSource(report))
  const { app, page } = await launchApp(sandbox, {
    DAWSHA_CLAUDE_COMMAND: process.execPath,
    DAWSHA_CLAUDE_ARGS: JSON.stringify([fixture])
  })
  try {
    await page.getByRole('button', { name: 'New Claude session in Smoke', exact: true }).click()
    await expect.poll(() => existsSync(report), { timeout: 60_000 }).toBe(true)
    const result = JSON.parse(readFileSync(report, 'utf8')) as Report

    expect(result.failure).toBeUndefined()
    expect([...result.tools].sort()).toEqual(['missions_draft', 'missions_list', 'missions_status'])
    for (const reply of [result.draft, result.list, result.status]) {
      expect(reply.error).toBeUndefined()
      expect(reply.result?.isError ?? false).toBe(false)
      expect(JSON.parse(text(reply))).not.toMatchObject({ ok: false })
      expect(text(reply)).not.toContain('dawsha-e2e-')
    }
    expect(result.id, text(result.draft)).not.toBe('')
    expect(text(result.list)).toContain(result.id)
    expect(text(result.status)).toContain(result.id)
    expect(text(result.status)).toContain('"draft"')
    expect(result.leakedToken).toBe(false)

    // What the person sees agrees: a draft that is still waiting for their approval, with the repository untouched.
    await page.locator('#missions-button').click()
    const view = page.locator('.missions')
    // The status chip, not the page text: the access help itself mentions drafts.
    await expect(view.locator('.mission-status[data-state="draft"]').first()).toBeVisible()
    await expect(view.getByRole('button', { name: 'Approve and start', exact: true })).toBeVisible()
    expect(readFileSync(join(sandbox.projectFolder, 'readme.md'), 'utf8')).toBe('Offline')
  } finally { await closeApp(app) }
})
