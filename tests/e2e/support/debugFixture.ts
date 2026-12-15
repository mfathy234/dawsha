import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createServer, type Server } from 'node:net'
import type { Page } from '@playwright/test'

export function put(root: string, rel: string, text: string): void {
  const full = join(root, ...rel.split('/'))
  mkdirSync(join(full, '..'), { recursive: true })
  writeFileSync(full, text)
}

export const SERVER = "const port = Number(process.argv[2] || 4391)\nrequire('node:http').createServer((q, s) => s.end('ok')).listen(port, () => console.log('Listening on http://localhost:' + port))\nsetInterval(() => {}, 1000)\n"

export interface CustomRun {
  name: string
  port: number
}

/** A checkout whose Run bar offers one custom server per entry; each is `node server.cjs <port>`. */
export function writeRunConfigs(root: string, entries: CustomRun[]): void {
  put(root, 'server.cjs', SERVER)
  const configurations = entries.map((entry) => ({ id: `.dawsha/run.json#${entry.name}`, name: entry.name, command: 'node', args: `server.cjs ${entry.port}`, cwd: '.', env: {}, url: `http://localhost:${entry.port}` }))
  put(root, '.dawsha/run.json', JSON.stringify({ configurations }, null, 2))
}

export const PROGRAM = Array.from({ length: 60 }, (_, index) => `// line ${index + 1}\nvar value${index + 1} = ${index + 1};`).join('\n').split('\n').slice(0, 60).join('\n') + '\n'

/** A Node app the fake debug adapter can stand in for: package.json start script plus src/Program.cs (the file the fake adapter stops in). */
export function writeDebuggable(root: string, port = 4392): void {
  put(root, 'package.json', JSON.stringify({ name: 'orders', private: true, scripts: { start: `node server.cjs ${port}` } }, null, 2))
  put(root, 'server.cjs', SERVER)
  put(root, 'src/Program.cs', PROGRAM)
}

export function occupy(port: number): Promise<Server> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.once('error', reject)
    server.listen(port, '127.0.0.1', () => resolve(server))
  })
}

/** Presses Run and trusts the configuration when the project's run.json asks first. */
export async function runGo(page: Page): Promise<void> {
  await page.locator('#run-go').click()
  const trust = page.locator('#run-trust')
  if (await trust.waitFor({ state: 'visible', timeout: 1500 }).then(() => true, () => false)) await page.locator('.dialog [data-confirm]').last().click()
}
