export const TESTING_IPC = {
  discover: 'testing:discover',
  run: 'testing:run',
  cancel: 'testing:cancel',
  coverage: 'testing:coverage',
  event: 'testing:event'
} as const satisfies Record<string, `testing:${string}`>

export type TestFramework = 'dotnet' | 'vitest' | 'jest' | 'pytest'
export type TestOutcome = 'pass' | 'fail' | 'skip'

export interface TestCase {
  /** Stable key: the fully qualified name (dotnet), `file::suite > name` (JS) or the pytest node id. */
  id: string
  framework: TestFramework
  name: string
  /** The class, suite or module the test sits in. */
  group: string
  /** Project-relative path with `/`, when known. */
  file?: string
  line?: number
  /** The project (csproj folder) a dotnet test belongs to, for the tree's first level. */
  project?: string
}

export interface TestResult {
  id: string
  outcome: TestOutcome
  ms: number
  message?: string
  expected?: string
  actual?: string
  stack?: string
  /** Where the failure happened, when the stack names a project file. */
  file?: string
  line?: number
}

export interface TestDiscoverRequest { folder: string }
export type TestDiscoverResult = { ok: true; tests: TestCase[]; frameworks: TestFramework[]; truncated: boolean } | { ok: false; error: string }

export type TestScope = { kind: 'all' } | { kind: 'ids'; ids: string[] }

export interface TestRunRequest {
  folder: string
  runId: string
  scope: TestScope
  coverage: boolean
  /** The tests the renderer resolved the scope to; main needs their framework, file and name to build a command. */
  tests: TestCase[]
  /** Files whose every test is in `tests`, so a runner can take the file without a name filter. */
  wholeFiles: string[]
}

export type TestRunStart = { ok: true } | { ok: false; error: string }

export interface TestEvent {
  runId: string
  /** A batch of results as they are read. */
  results?: TestResult[]
  /** Tests the run found that the tree did not know yet. */
  found?: TestCase[]
  note?: string
  done?: { ok: boolean; cancelled?: boolean; error?: string; coverage: boolean }
}

export interface TestCoverageLine { line: number; hits: number; partial?: boolean }
export type TestCoverageResult = { ok: true; lines: TestCoverageLine[]; updatedAt: number } | { ok: false; error: string }

export interface TestingApi {
  discover(request: TestDiscoverRequest): Promise<TestDiscoverResult>
  run(request: TestRunRequest): Promise<TestRunStart>
  cancel(runId: string): Promise<void>
  coverage(request: { folder: string; path: string }): Promise<TestCoverageResult>
  onEvent(listener: (event: TestEvent) => void): () => void
}
