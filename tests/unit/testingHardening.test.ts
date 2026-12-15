import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { resolvePython } from '../../src/main/pythonCommand'
import type { TestExec } from '../../src/main/testing/exec'
import { planRun } from '../../src/main/testing/plan'
import { resolveSelection } from '../../src/main/testing/selection'
import { TestingService } from '../../src/main/testing/service'
import type { TestCase, TestEvent } from '../../src/shared/testingIpc'

const dotnet = (id: string, file = 'tests/A.cs'): TestCase => ({ id, framework: 'dotnet', name: 'x', group: 'g', file })

describe('resolvePython', () => {
  it('uses python on Windows without looking', async () => {
    expect(await resolvePython({ platform: 'win32', lookup: async () => false })).toBe('python')
  })

  it('prefers python3 elsewhere and falls back to python when it is missing', async () => {
    expect(await resolvePython({ platform: 'linux', lookup: async (name) => name === 'python3' })).toBe('python3')
    expect(await resolvePython({ platform: 'linux', lookup: async () => false })).toBe('python')
  })
})

describe('selection', () => {
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-sel-')))

  it('refuses a selection when nothing was discovered', async () => {
    const result = await resolveSelection(root, undefined, ['A.B'], [])
    expect(result).toMatchObject({ ok: false })
  })

  it('refuses an id that was never discovered', async () => {
    const result = await resolveSelection(root, new Map([['A.B', dotnet('A.B')]]), ['A.C'], [])
    expect(result).toMatchObject({ ok: false, error: expect.stringContaining('not one of the tests') })
  })

  it('refuses option-like ids and files that leave the checkout', async () => {
    for (const bad of ['-x', '--config=evil']) {
      expect(await resolveSelection(root, new Map([[bad, dotnet(bad)]]), [bad], [])).toMatchObject({ ok: false })
    }
    for (const file of ['../outside.test.ts', '-evil.ts', '/etc/passwd', 'a/../../b.ts']) {
      expect(await resolveSelection(root, new Map([['t', dotnet('t', file)]]), ['t'], [])).toMatchObject({ ok: false, error: expect.stringContaining('not inside') })
    }
  })

  it('returns the discovered test, not the one the request described, and keeps only known whole files', async () => {
    const known = dotnet('A.B', 'tests/A.cs')
    const result = await resolveSelection(root, new Map([['A.B', known]]), ['A.B'], ['tests/A.cs', 'other.ts'])
    expect(result).toEqual({ ok: true, tests: [known], wholeFiles: ['tests/A.cs'] })
  })
})

describe('planning', () => {
  const base = { folder: '/repo', all: false, coverage: false, dataDir: '/data/x', node: 'node', wholeFiles: [] as string[] }

  it('puts pytest test paths after -- and uses the resolved interpreter', () => {
    const tests: TestCase[] = [{ id: 'tests/test_a.py::test_x', framework: 'pytest', name: 'test_x', group: '', file: 'tests/test_a.py' }, { id: '--rootdir=/::x', framework: 'pytest', name: 'x', group: '' }]
    const run = planRun({ ...base, framework: 'pytest', tests, python: 'python3' })
    expect(run.program).toBe('python3')
    expect(run.args.slice(run.args.indexOf('--'))).toEqual(['--', 'tests/test_a.py::test_x'])
  })

  it('drops script test files that are unsafe', () => {
    const tests: TestCase[] = [{ id: 'a', framework: 'vitest', name: 'a', group: '', file: '--config=x' }, { id: 'b', framework: 'vitest', name: 'b', group: '', file: '../b.test.ts' }]
    const args = planRun({ ...base, framework: 'vitest', tests }).args
    expect(args.some((arg) => arg.includes('--config=x') || arg.includes('..'))).toBe(false)
  })

  it('asks dotnet for one report per test project', () => {
    const run = planRun({ ...base, framework: 'dotnet', tests: [], all: true, dotnetTarget: 'x.sln' })
    expect(run.args).toContain('trx;LogFilePrefix=run')
  })
})

describe('service', () => {
  const make = (exec: TestExec, root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-svc-')))): { svc: TestingService; events: TestEvent[]; root: string } => {
    const events: TestEvent[] = []
    return { svc: new TestingService(exec, join(root, 'data'), (event) => events.push(event), 'node', async () => 'python3'), events, root }
  }

  it('keeps folders that differ only by case apart', () => {
    const { svc } = make(async () => ({ code: 0, stdout: '', stderr: '' }))
    const dir = (folder: string): string => (svc as unknown as { dataDir(folder: string): string }).dataDir(folder)
    expect(dir('/work/App')).not.toBe(dir('/work/app'))
    expect(dir('/work/App')).toBe(dir('/work/App/'))
  })

  it('cancels a discovery in flight on shutdown and waits for it', async () => {
    const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-disc-')))
    const folder = join(root, 'proj')
    mkdirSync(folder, { recursive: true })
    writeFileSync(join(folder, 'package.json'), JSON.stringify({ devDependencies: { vitest: '3.0.0' } }))
    let started!: () => void
    const begun = new Promise<void>((resolve) => { started = resolve })
    let sawAbort = false
    const exec: TestExec = (_command, options) => new Promise((resolve) => {
      started()
      options.signal.addEventListener('abort', () => { sawAbort = true; resolve({ code: null, stdout: '', stderr: '', cancelled: true }) }, { once: true })
    })
    const { svc } = make(exec, root)
    const discovery = svc.discover(folder)
    await begun
    await svc.closeAll()
    expect(sawAbort).toBe(true)
    expect(await discovery).toMatchObject({ ok: false })
  })

  it('refuses to run a selection that was not discovered', async () => {
    const { svc, root } = make(async () => ({ code: 0, stdout: '', stderr: '' }))
    const result = await svc.run({ folder: root, runId: 'r', scope: { kind: 'ids', ids: ['Evil.Test'] }, coverage: false, tests: [dotnet('Evil.Test')], wholeFiles: [] })
    expect(result).toMatchObject({ ok: false })
  })

  it('merges the reports of several dotnet test projects and reconciles the exit status', async () => {
    const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-multi-')))
    const folder = join(root, 'proj')
    mkdirSync(join(folder, 'A.Tests'), { recursive: true })
    mkdirSync(join(folder, 'B.Tests'), { recursive: true })
    const sdk = '<Project><ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" Version="17" /></ItemGroup></Project>'
    writeFileSync(join(folder, 'A.Tests', 'A.Tests.csproj'), sdk)
    writeFileSync(join(folder, 'B.Tests', 'B.Tests.csproj'), sdk)
    writeFileSync(join(folder, 'All.sln'), '')
    const trx = (name: string, outcome: string): string => `<TestRun xmlns="http://microsoft.com/schemas/VisualStudio/TeamTest/2010"><Results><UnitTestResult testId="t" testName="${name}" duration="00:00:00.001" outcome="${outcome}" /></Results></TestRun>`
    for (const outcome of ['Passed', 'Failed']) {
      const exit = outcome === 'Failed' ? 1 : 0
      const exec: TestExec = async (command) => {
        if (command.args.includes('--list-tests')) return { code: 0, stdout: 'The following Tests are available:\n    A.Tests.T.One\n    B.Tests.T.Two\n', stderr: '' }
        const dir = command.args[command.args.indexOf('--results-directory') + 1]
        mkdirSync(dir, { recursive: true })
        writeFileSync(join(dir, 'run_a.trx'), trx('A.Tests.T.One', 'Passed'))
        writeFileSync(join(dir, 'run_b.trx'), trx('B.Tests.T.Two', outcome))
        return { code: exit, stdout: '', stderr: '' }
      }
      const { svc, events } = make(exec, root)
      await svc.run({ folder, runId: `m-${outcome}`, scope: { kind: 'all' }, coverage: false, tests: [], wholeFiles: [] })
      for (let i = 0; i < 200 && !events.some((event) => event.done); i++) await new Promise((resolve) => setTimeout(resolve, 20))
      const results = events.flatMap((event) => event.results ?? [])
      expect(results.map((result) => result.id).sort()).toEqual(['A.Tests.T.One', 'B.Tests.T.Two'])
      expect(results.find((result) => result.id === 'B.Tests.T.Two')?.outcome).toBe(outcome === 'Failed' ? 'fail' : 'pass')
      expect(events.at(-1)?.done?.ok).toBe(true)
    }
  })

  it('reports a failing exit with no failing test as an error', async () => {
    const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-exit-')))
    const folder = join(root, 'proj')
    mkdirSync(join(folder, 'A.Tests'), { recursive: true })
    writeFileSync(join(folder, 'A.Tests', 'A.Tests.csproj'), '<Project><ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" Version="17" /></ItemGroup></Project>')
    const exec: TestExec = async (command) => {
      const dir = command.args[command.args.indexOf('--results-directory') + 1]
      mkdirSync(dir, { recursive: true })
      writeFileSync(join(dir, 'run.trx'), '<TestRun xmlns="http://microsoft.com/schemas/VisualStudio/TeamTest/2010"><Results><UnitTestResult testId="t" testName="A.Tests.T.One" duration="00:00:00.001" outcome="Passed" /></Results></TestRun>')
      return { code: 1, stdout: 'build failed in B', stderr: '' }
    }
    const { svc, events } = make(exec, root)
    await svc.run({ folder, runId: 'e', scope: { kind: 'all' }, coverage: false, tests: [], wholeFiles: [] })
    for (let i = 0; i < 200 && !events.some((event) => event.done); i++) await new Promise((resolve) => setTimeout(resolve, 20))
    expect(events.at(-1)?.done).toMatchObject({ ok: false })
    expect(events.at(-1)?.done?.error).toContain('exited with code 1')
  })
})
