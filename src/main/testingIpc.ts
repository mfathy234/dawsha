import { onAreaShutdown } from './areaShutdown'
import { app } from 'electron'
import { join } from 'node:path'
import { TESTING_IPC, type TestCase, type TestEvent, type TestFramework, type TestRunRequest } from '../shared/testingIpc'
import { handleOwned, type AreaIpcContext } from './areaContext'
import { defaultExec } from './testing/exec'
import { TestingService } from './testing/service'

const NOT_PROJECT = 'This folder is not one of your projects.'
const FRAMEWORKS = new Set<string>(['dotnet', 'vitest', 'jest', 'pytest'])
const short = (value: unknown, max: number): string | undefined => (typeof value === 'string' && value.length <= max ? value : undefined)

function cleanCase(value: unknown): TestCase | null {
  const row = value as Partial<TestCase> | null
  const id = short(row?.id, 600)
  const name = short(row?.name, 600)
  if (!id || name === undefined || typeof row?.framework !== 'string' || !FRAMEWORKS.has(row.framework)) return null
  return { id, name, framework: row.framework as TestFramework, group: short(row.group, 600) ?? '', ...(short(row.file, 600) ? { file: row.file } : {}), ...(typeof row.line === 'number' ? { line: row.line } : {}), ...(short(row.project, 200) ? { project: row.project } : {}) }
}

export function registerTestingIpc(context: AreaIpcContext): void {
  let service: TestingService | null = null
  const get = (): TestingService => {
    service ??= new TestingService(defaultExec(), join(app.getPath('userData'), 'testing'), (event: TestEvent) => {
      const window = context.window()
      if (window && !window.isDestroyed() && !window.webContents.isDestroyed()) window.webContents.send(TESTING_IPC.event, event)
    }, process.execPath)
    return service
  }
  onAreaShutdown('test runs', () => service?.closeAll())

  handleOwned(context, TESTING_IPC.discover, async (_event, request: { folder?: unknown }) => {
    const root = await context.known(request?.folder)
    return root ? get().discover(root) : { ok: false, error: NOT_PROJECT }
  })
  handleOwned(context, TESTING_IPC.run, async (_event, request: Partial<TestRunRequest>) => {
    const root = await context.known(request?.folder)
    const runId = short(request?.runId, 80)
    if (!root || !runId) return { ok: false, error: NOT_PROJECT }
    const tests = (Array.isArray(request.tests) ? request.tests.slice(0, 20000) : []).map(cleanCase).filter((test): test is TestCase => test !== null)
    const scope = request.scope?.kind === 'ids' ? { kind: 'ids' as const, ids: tests.map((test) => test.id) } : { kind: 'all' as const }
    const wholeFiles = (Array.isArray(request.wholeFiles) ? request.wholeFiles : []).filter((file): file is string => typeof file === 'string' && file.length < 600).slice(0, 5000)
    return get().run({ folder: root, runId, scope, coverage: request.coverage === true, tests, wholeFiles })
  })
  handleOwned(context, TESTING_IPC.cancel, (_event, runId: unknown) => {
    if (typeof runId === 'string') service?.cancel(runId)
  })
  handleOwned(context, TESTING_IPC.coverage, async (_event, request: { folder?: unknown; path?: unknown }) => {
    const root = await context.known(request?.folder)
    const path = short(request?.path, 600)
    if (!root || !path) return { ok: false, error: NOT_PROJECT }
    return service?.coverage(root, path) ?? { ok: false, error: 'Run the tests with coverage on to see which lines they cover.' }
  })
}
