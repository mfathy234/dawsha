import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { closeApp, createSandbox, launchApp } from '../e2e/helpers'

const MANAGERS = /(^|[\\/])(npm|pnpm|yarn|dotnet|python3?|pip)(\.cmd|\.exe)?$/i

test('with the JWT, JSON, Encrypt, Mocks and Dependencies views hidden the app starts no package manager and main never blocks', async () => {
  const sandbox = createSandbox()
  const stub = join(sandbox.root, 'deps-stub')
  mkdirSync(stub, { recursive: true })
  writeFileSync(join(sandbox.projectFolder, 'package.json'), JSON.stringify({ name: 'idle', version: '1.0.0' }))
  writeFileSync(join(stub, 'check-npm.txt'), '{}')
  const { app, page } = await launchApp(sandbox, { DAWSHA_DEPS_STUB: stub })
  try {
    await app.evaluate(({ app: electronApp }) => {
      const spawned: string[] = []
      const childProcess = process.mainModule!.require('node:child_process') as typeof import('node:child_process')
      for (const name of ['spawn', 'execFile', 'exec'] as const) {
        const original = childProcess[name] as (...args: unknown[]) => unknown
        ;(childProcess as unknown as Record<string, unknown>)[name] = (...args: unknown[]): unknown => {
          spawned.push(`${String(args[0])} ${Array.isArray(args[1]) ? args[1].join(' ') : ''}`)
          return original.apply(childProcess, args)
        }
      }
      ;(globalThis as unknown as { __spawned: string[] }).__spawned = spawned
      void electronApp
    })
    await page.locator('#files-button').click()
    await page.waitForTimeout(8000)
    await page.locator('#http-button').click()
    await page.waitForTimeout(8000)
    expect(existsSync(join(sandbox.userData, 'crypto-keys.json'))).toBe(false)
    const spawned = await app.evaluate(() => (globalThis as unknown as { __spawned: string[] }).__spawned)
    expect(spawned.filter((line) => MANAGERS.test(line.split(' ')[0]) || /\b(outdated|--outdated|pip list)\b/.test(line))).toEqual([])
    const log = await app.evaluate(({ app: electronApp }) => electronApp.getPath('logs'))
    const slow = join(log, 'dawsha-slow.log')
    expect(existsSync(slow) ? readFileSync(slow, 'utf8') : '').not.toContain('main blocked')
  } finally {
    await closeApp(app)
  }
})

test('the heaviest Encrypt & decrypt work (scrypt, PBKDF2 at its limit, RSA key generation) never blocks main', async () => {
  const sandbox = createSandbox()
  const { app, page } = await launchApp(sandbox)
  try {
    await page.locator('#tools-button').click()
    await page.locator('[data-rail="encrypt"]').click()
    const run = (alg: string, iterations: string) => page.evaluate(async ([id, count]) => {
      const tool = (window.gridApi as unknown as { cryptoTool: { run(request: object): Promise<{ ok: boolean }> } }).cryptoTool
      return tool.run({ alg: id, decrypt: false, input: 'x'.repeat(1_000_000), outputFormat: 0, keyFormat: 0, key: '', passphrase: 'pw', salt: '00112233445566778899aabbccddeeff', iterations: count, ivMode: 0, iv: '', aad: '', combine: true, publicKey: '', privateKey: '' })
    }, [alg, iterations])
    const results = await Promise.all([run('scrypt-gcm', '131072'), run('pbkdf2-gcm', '2000000'), page.evaluate(() => (window.gridApi as unknown as { cryptoTool: { keyPair(): Promise<{ ok: boolean }> } }).cryptoTool.keyPair())])
    expect(results.every((result) => result.ok)).toBe(true)
    const log = await app.evaluate(({ app: electronApp }) => electronApp.getPath('logs'))
    const slow = join(log, 'dawsha-slow.log')
    expect(existsSync(slow) ? readFileSync(slow, 'utf8') : '').not.toContain('main blocked')
  } finally {
    await closeApp(app)
  }
})
