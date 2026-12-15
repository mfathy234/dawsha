import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import { buildLaunchRequest } from '../../src/main/debug/launchRequests'
import type { ResolvedConfig } from '../../src/main/debug/configs'
import { isSafeTestFile, testDebugConfig } from '../../src/main/debug/testConfig'

const roots: string[] = []
const project = (withVitest: boolean): string => {
  const root = mkdtempSync(join(tmpdir(), 'dawsha-dbgtest-'))
  roots.push(root)
  if (withVitest) {
    mkdirSync(join(root, 'node_modules', 'vitest'), { recursive: true })
    writeFileSync(join(root, 'node_modules', 'vitest', 'vitest.mjs'), '')
  }
  return root
}
afterEach(() => { for (const root of roots.splice(0)) rmSync(root, { recursive: true, force: true }) })

const toolchain = { location: async () => ({ entry: '/js-debug/dapDebugServer.js' }), dotnetDebugger: async () => 'netcoredbg', status: async () => ({ installed: true }) } as never

describe('debugging one JavaScript test', () => {
  it.each(['-r', '--require=evil.js', '../outside.test.ts', 'src/../../x.test.ts', '/etc/x.test.ts', 'C:\\x.test.ts', '\\\\host\\share\\x.test.ts', ''])('refuses the test file %s', async (file) => {
    const result = await testDebugConfig(project(true), { framework: 'vitest', file, name: 'a' })
    expect(result).toBe('That test file is not inside this project.')
    expect(isSafeTestFile(file)).toBe(false)
  })

  it('says what is missing when the runner is not installed', async () => {
    const result = await testDebugConfig(project(false), { framework: 'vitest', file: 'src/a.test.ts', name: 'sums (a+b)' })
    expect(typeof result).toBe('string')
    expect(result).toContain('vitest')
  })

  it('runs the runner script for the one test, with the name escaped for its filter', async () => {
    const root = project(true)
    const config = await testDebugConfig(root, { framework: 'vitest', file: 'src/a.test.ts', name: 'sums (a+b)' }) as ResolvedConfig
    expect(config.testLaunch?.program).toBe('node_modules/vitest/vitest.mjs')
    expect(config.testLaunch?.args).toEqual(['run', 'src/a.test.ts', '-t', 'sums \\(a\\+b\\)', '--pool=forks', '--no-file-parallelism'])
    const launch = await buildLaunchRequest({ config, root, cwd: root, appId: 'x', env: {}, extraArgs: '', breakpoints: {}, exceptions: [], toolchain, fakeAdapter: null })
    expect(launch.ok).toBe(true)
    if (!launch.ok || !('request' in launch)) return
    expect(launch.request.family).toBe('node')
    expect(launch.request.args).toMatchObject({ type: 'pwa-node', program: join(root, 'node_modules/vitest/vitest.mjs'), args: config.testLaunch?.args, autoAttachChildProcesses: true })
  })

  it('starts a package script once: the manager runs the script and only the arguments after it go to the application', async () => {
    const root = project(false)
    const config = { id: 'package.json#dev', name: 'app: dev', app: 'app', group: 'Node', groupShort: 'Node', kind: 'node', source: 'package.json', cwd: '.', command: 'npm', args: 'run dev', env: {}, appArgs: [], manager: 'npm', script: 'dev', canDebug: true, canHot: false } as unknown as ResolvedConfig
    const bare = await buildLaunchRequest({ config, root, cwd: root, appId: 'x', env: {}, extraArgs: 'run dev', breakpoints: {}, exceptions: [], toolchain, fakeAdapter: null })
    expect(bare.ok && 'request' in bare && bare.request.args).toMatchObject({ runtimeExecutable: 'npm', runtimeArgs: ['run', 'dev'] })
    const typed = await buildLaunchRequest({ config, root, cwd: root, appId: 'x', env: {}, extraArgs: 'run dev --port 4000', breakpoints: {}, exceptions: [], toolchain, fakeAdapter: null })
    expect(typed.ok && 'request' in typed && typed.request.args).toMatchObject({ runtimeExecutable: 'npm', runtimeArgs: ['run', 'dev', '--', '--port', '4000'] })
  })
})
