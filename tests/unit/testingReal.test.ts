import { execFile } from 'node:child_process'
import { mkdtempSync, mkdirSync, realpathSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { describe, expect, it } from 'vitest'
import { realExec } from '../../src/main/testing/exec'
import { TestingService } from '../../src/main/testing/service'
import type { TestEvent } from '../../src/shared/testingIpc'

const run = promisify(execFile)
const enabled = process.env.DAWSHA_REAL_TESTS === '1'

/** Needs the dotnet SDK and a NuGet feed: set DAWSHA_REAL_TESTS=1 to run it. */
describe.skipIf(!enabled)('a real dotnet test run', () => {
  it('discovers and runs the tests of a fresh xunit project, with coverage', async () => {
    const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'dawsha-real-tests-')))
    const folder = join(root, 'proj')
    mkdirSync(folder)
    await run('dotnet', ['new', 'xunit', '-o', 'Sample.Tests', '--no-restore'], { cwd: folder })
    const events: TestEvent[] = []
    const service = new TestingService(realExec, join(root, 'data'), (event) => events.push(event), process.execPath)
    const found = await service.discover(folder)
    expect(found.ok && found.tests.length).toBeGreaterThan(0)
    const tests = found.ok ? found.tests : []
    await service.run({ folder, runId: 'real', scope: { kind: 'all' }, coverage: true, tests, wholeFiles: [] })
    for (let i = 0; i < 1200 && !events.some((event) => event.done); i++) await new Promise((resolve) => setTimeout(resolve, 500))
    expect(events.at(-1)?.done).toMatchObject({ ok: true })
    expect(events.flatMap((event) => event.results ?? []).some((result) => result.outcome === 'pass')).toBe(true)
  }, 600_000)
})
