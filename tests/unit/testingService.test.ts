import { cpSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { acquireBuildLane, withBuildLane } from '../../src/main/buildLane'
import { stubExec } from '../../src/main/testing/exec'
import { planRun } from '../../src/main/testing/plan'
import { TestingService } from '../../src/main/testing/service'
import type { TestEvent } from '../../src/shared/testingIpc'

function project(): { folder: string; stub: string; data: string } {
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-testing-')))
  const folder = join(root, 'proj')
  const stub = join(root, 'stub')
  mkdirSync(join(folder, 'tests', 'Shop.Api.Tests'), { recursive: true })
  mkdirSync(stub, { recursive: true })
  cpSync(join(__dirname, 'fixtures', 'testing'), stub, { recursive: true })
  writeFileSync(join(folder, 'tests', 'Shop.Api.Tests', 'Shop.Api.Tests.csproj'), '<Project><ItemGroup><PackageReference Include="Microsoft.NET.Test.Sdk" Version="17" /></ItemGroup></Project>')
  writeFileSync(join(folder, 'tests', 'Shop.Api.Tests', 'OrdersControllerTests.cs'), 'public class OrdersControllerTests\n{\n    [Fact]\n    public void Get_sums_line_totals()\n    {\n    }\n}\n')
  writeFileSync(join(folder, 'package.json'), JSON.stringify({ devDependencies: { vitest: '3.0.0' } }))
  return { folder, stub, data: join(root, 'data') }
}

function service(p: ReturnType<typeof project>): { svc: TestingService; events: TestEvent[] } {
  const events: TestEvent[] = []
  return { svc: new TestingService(stubExec(p.stub), p.data, (event) => events.push(event), 'node'), events }
}

const finished = async (events: TestEvent[]): Promise<void> => {
  for (let i = 0; i < 200 && !events.some((event) => event.done); i++) await new Promise((resolve) => setTimeout(resolve, 20))
}

describe('discovery', () => {
  it('lists dotnet tests with their file and line, and vitest tests', async () => {
    const p = project()
    const { svc } = service(p)
    const found = await svc.discover(p.folder)
    expect(found.ok && found.frameworks).toEqual(['dotnet', 'vitest'])
    const tests = found.ok ? found.tests : []
    const sums = tests.find((t) => t.name === 'Get_sums_line_totals')
    expect(sums).toMatchObject({ file: 'tests/Shop.Api.Tests/OrdersControllerTests.cs', line: 4, project: 'Shop.Api.Tests', group: 'OrdersControllerTests' })
    expect(tests.filter((t) => t.framework === 'vitest')).toHaveLength(3)
    expect(readFileSync(join(p.stub, 'runs.log'), 'utf8')).toContain('--list-tests')
  })

  it('reports an empty project without running anything', async () => {
    const p = project()
    const empty = join(p.folder, '..', 'empty')
    mkdirSync(empty)
    const { svc } = service(p)
    expect(await svc.discover(empty)).toEqual({ ok: true, tests: [], frameworks: [], truncated: false })
  })
})

describe('running', () => {
  it('streams results, adds tests it did not know and keeps coverage for a file', async () => {
    const p = project()
    const { svc, events } = service(p)
    const known = [{ id: 'Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals', framework: 'dotnet' as const, name: 'Get_sums_line_totals', group: 'OrdersControllerTests', project: 'Shop.Api.Tests' }]
    await svc.discover(p.folder)
    expect(await svc.run({ folder: p.folder, runId: 'r1', scope: { kind: 'ids', ids: [known[0].id] }, coverage: true, tests: known, wholeFiles: [] })).toEqual({ ok: true })
    await finished(events)
    const results = events.flatMap((e) => e.results ?? [])
    expect(results.find((r) => r.id === known[0].id)).toMatchObject({ outcome: 'fail', expected: '124.00', actual: '81.50' })
    expect(events.flatMap((e) => e.found ?? []).length).toBeGreaterThan(0)
    expect(events.at(-1)?.done).toMatchObject({ ok: true, coverage: true })
    const log = readFileSync(join(p.stub, 'runs.log'), 'utf8')
    expect(log).toContain('--filter FullyQualifiedName~Shop.Api.Tests.OrdersControllerTests.Get_sums_line_totals')
    expect(log).toContain('--artifacts-path')
    expect(log).toContain('XPlat Code Coverage')
    expect(svc.coverage(p.folder, 'src/Shop.Api/OrdersController.cs')).toMatchObject({ ok: true, lines: [{ line: 10, hits: 3 }, { line: 11, partial: true }, { line: 12, hits: 0 }] })
  })

  it('refuses a second run in the same folder and can cancel the first', async () => {
    const p = project()
    writeFileSync(join(p.stub, 'delay-ms.txt'), '5000')
    const { svc, events } = service(p)
    await svc.run({ folder: p.folder, runId: 'slow', scope: { kind: 'all' }, coverage: false, tests: [], wholeFiles: [] })
    expect(await svc.run({ folder: p.folder, runId: 'second', scope: { kind: 'all' }, coverage: false, tests: [], wholeFiles: [] })).toMatchObject({ ok: false })
    svc.cancel('slow')
    await finished(events)
    expect(events.at(-1)?.done).toMatchObject({ ok: false, cancelled: true })
  })

  it('says why a run failed', async () => {
    const p = project()
    writeFileSync(join(p.stub, 'fail.txt'), 'dotnet is not installed')
    const { svc, events } = service(p)
    await svc.run({ folder: p.folder, runId: 'bad', scope: { kind: 'all' }, coverage: false, tests: [], wholeFiles: [] })
    await finished(events)
    expect(events.at(-1)?.done?.error).toContain('dotnet is not installed')
  })
})

describe('planning', () => {
  const base = { folder: '/repo', all: false, coverage: false, dataDir: '/data/x', node: 'node', wholeFiles: [] as string[] }
  const tests = [{ id: 'pricing.test.ts::a (b)', framework: 'vitest' as const, name: 'a (b)', group: '', file: 'pricing.test.ts' }]

  it('takes a whole file without a name filter and escapes names for a partial one', () => {
    expect(planRun({ ...base, framework: 'vitest', tests, wholeFiles: ['pricing.test.ts'] }).args).not.toContain('-t')
    const partial = planRun({ ...base, framework: 'vitest', tests })
    expect(partial.args).toContain('-t')
    expect(partial.args[partial.args.indexOf('-t') + 1]).toBe('a \\(b\\)')
  })

  it('builds tests into their own artifacts path', () => {
    const run = planRun({ ...base, framework: 'dotnet', tests: [], all: true, dotnetTarget: 'x.sln' })
    expect(run.args).toEqual(expect.arrayContaining(['--artifacts-path']))
    expect(run.args.join(' ').replace(/[\\]/g, '/')).toContain('/data/x')
  })

  it('never lets an unsafe id into the dotnet filter', () => {
    const run = planRun({ ...base, framework: 'dotnet', tests: [{ id: 'A.B;rm -rf', framework: 'dotnet', name: 'x', group: '' }] })
    expect(run.args).not.toContain('--filter')
  })
})

describe('build lane', () => {
  it('runs one build of a key at a time, in order', async () => {
    const order: string[] = []
    const first = withBuildLane('k', async () => { order.push('a1'); await new Promise((r) => setTimeout(r, 40)); order.push('a2') })
    const second = withBuildLane('k', async () => { order.push('b') })
    const other = withBuildLane('other', async () => { order.push('o') })
    await Promise.all([first, second, other])
    expect(order.indexOf('b')).toBeGreaterThan(order.indexOf('a2'))
    expect(order.indexOf('o')).toBeLessThan(order.indexOf('a2'))
    const release = await acquireBuildLane('k')
    release()
  })
})
