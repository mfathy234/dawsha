import { createHash } from 'node:crypto'
import { mkdir, readdir, readFile, rm, stat } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { acquireBuildLane } from '../buildLane'
import { resolvePython } from '../pythonCommand'
import { normalizeFolder } from '../../shared/folderKey'
import { coverageFor, mergeCoverage, parseCobertura, parseLcov, type CoverageMap } from '../../shared/testCoverage'
import { parseDotnetList, parseJestJson, parseJunit, parsePytestCollect, parseTrx, parseVitestList } from '../../shared/testParse'
import { scanTests, scannedId } from '../../shared/testScan'
import type { TestCase, TestCoverageResult, TestDiscoverResult, TestEvent, TestFramework, TestResult, TestRunRequest, TestRunStart } from '../../shared/testingIpc'
import { detectTests, type Detection } from './detect'
import type { TestExec } from './exec'
import { planRun, nodeBin, type PlannedRun } from './plan'
import { resolveSelection } from './selection'

const RUN_TIMEOUT_MS = 15 * 60 * 1000
const DISCOVER_TIMEOUT_MS = 3 * 60 * 1000
const BATCH = 200
const MAX_TESTS = 20000

interface ActiveRun { folder: string; abort: AbortController }

const errorText = (text: string): string => text.trim().split(/\r?\n/).filter(Boolean).slice(-6).join('\n').slice(0, 800)

export class TestingService {
  private readonly active = new Map<string, ActiveRun>()
  private readonly coverageByFolder = new Map<string, { map: CoverageMap; at: number }>()
  private readonly discovered = new Map<string, Map<string, TestCase>>()
  private readonly discoveries = new Set<{ abort: AbortController; settled: Promise<unknown> }>()
  private readonly runs = new Set<Promise<void>>()

  constructor(private readonly exec: TestExec, private readonly dataRoot: string, private readonly emit: (event: TestEvent) => void, private readonly node: string, private readonly python: () => Promise<string> = resolvePython) {}

  private dataDir(folder: string): string {
    return join(this.dataRoot, createHash('sha1').update(normalizeFolder(folder)).digest('hex').slice(0, 12))
  }

  async discover(folder: string): Promise<TestDiscoverResult> {
    const abort = new AbortController()
    const entry = { abort, settled: Promise.resolve() as Promise<unknown> }
    const work = this.discoverIn(folder, abort.signal)
    entry.settled = work.catch(() => undefined)
    this.discoveries.add(entry)
    try {
      return await work
    } finally {
      this.discoveries.delete(entry)
    }
  }

  private async discoverIn(folder: string, signal: AbortSignal): Promise<TestDiscoverResult> {
    const detection = await detectTests(folder)
    if (!detection.frameworks.length) {
      this.discovered.set(normalizeFolder(folder), new Map())
      return { ok: true, tests: [], frameworks: [], truncated: false }
    }
    const tests: TestCase[] = []
    const notes: string[] = []
    for (const framework of detection.frameworks) {
      if (signal.aborted) return { ok: false, error: 'Test discovery was stopped.' }
      const found = await this.discoverOne(folder, framework, detection, signal).catch((error: Error) => ({ error: error.message }))
      if ('error' in found) notes.push(found.error)
      else tests.push(...found)
    }
    if (signal.aborted) return { ok: false, error: 'Test discovery was stopped.' }
    if (!tests.length && notes.length) return { ok: false, error: notes.join('\n') }
    const listed = tests.slice(0, MAX_TESTS)
    this.discovered.set(normalizeFolder(folder), new Map(listed.map((test) => [test.id, test])))
    return { ok: true, tests: listed, frameworks: detection.frameworks, truncated: tests.length > MAX_TESTS || detection.truncated }
  }

  private async discoverOne(folder: string, framework: TestFramework, detection: Detection, signal: AbortSignal): Promise<TestCase[] | { error: string }> {
    const options = { signal, timeoutMs: DISCOVER_TIMEOUT_MS }
    if (framework === 'dotnet') return this.discoverDotnet(folder, detection, options)
    if (framework === 'pytest') {
      const run = await this.exec({ program: await this.python(), args: ['-m', 'pytest', '--collect-only', '-q', '-p', 'no:cacheprovider'], env: { PYTHONUNBUFFERED: '1' }, cwd: folder }, options)
      if (run.error) return { error: run.error }
      const tests = parsePytestCollect(run.stdout)
      return tests.length || run.code === 0 ? tests : { error: `pytest found no tests.\n${errorText(run.stderr || run.stdout)}` }
    }
    return this.discoverScript(folder, framework, options)
  }

  private async discoverDotnet(folder: string, detection: Detection, options: { signal: AbortSignal; timeoutMs: number }): Promise<TestCase[] | { error: string }> {
    const listed: TestCase[] = []
    const release = await acquireBuildLane(folder)
    try {
      for (const target of detection.dotnetTargets) {
        const plan = planRun({ folder, framework: 'dotnet', tests: [], wholeFiles: [], all: true, coverage: false, dataDir: this.dataDir(folder), node: this.node, dotnetTarget: target })
        const args = [...plan.args.slice(0, plan.args.indexOf('--results-directory')), '--list-tests']
        const run = await this.exec({ ...plan, args }, options)
        if (run.error) return { error: run.error }
        listed.push(...parseDotnetList(run.stdout))
        if (!parseDotnetList(run.stdout).length && run.code) return { error: `dotnet test could not list tests.\n${errorText(run.stdout || run.stderr)}` }
      }
    } finally {
      release()
    }
    return this.locateDotnet(folder, detection, listed)
  }

  private async locateDotnet(folder: string, detection: Detection, listed: TestCase[]): Promise<TestCase[]> {
    const index = new Map<string, { file: string; line: number }>()
    for (const file of detection.csFiles.slice(0, 3000)) {
      const info = await stat(join(folder, file)).catch(() => null)
      if (!info || info.size > 1_000_000) continue
      const text = await readFile(join(folder, file), 'utf8').catch(() => '')
      if (!/\[(Fact|Theory|Test|TestCase|TestMethod|DataTestMethod)\b/.test(text)) continue
      for (const test of scanTests(text, file)) index.set(`${test.group}.${test.name}`, { file, line: test.line })
    }
    const projects = detection.csprojs.map((path) => ({ dir: path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '', name: path.replace(/^.*\//, '').replace(/\.csproj$/i, '') }))
    return listed.map((test) => {
      const parts = test.id.split('.')
      const hit = index.get(parts.slice(-2).join('.'))
      if (!hit) return test
      const project = projects.filter((p) => hit.file.startsWith(`${p.dir}/`)).sort((a, b) => b.dir.length - a.dir.length)[0]
      return { ...test, group: parts.length > 1 ? parts[parts.length - 2] : test.group, file: hit.file, line: hit.line, ...(project ? { project: project.name } : {}) }
    })
  }

  private async discoverScript(folder: string, framework: 'vitest' | 'jest', options: { signal: AbortSignal; timeoutMs: number }): Promise<TestCase[] | { error: string }> {
    const env = { ELECTRON_RUN_AS_NODE: '1', CI: '1', FORCE_COLOR: '0' }
    if (framework === 'vitest') {
      const run = await this.exec({ program: this.node, args: [nodeBin(folder, 'vitest', 'vitest.mjs'), 'list', '--json'], env, cwd: folder }, options)
      if (run.error) return { error: run.error }
      const start = run.stdout.indexOf('[')
      const tests = start >= 0 ? parseVitestList(run.stdout.slice(start), folder) : []
      if (tests.length) return tests
      if (run.code) return { error: `vitest could not list tests.\n${errorText(run.stderr || run.stdout)}` }
      return tests
    }
    const run = await this.exec({ program: this.node, args: [nodeBin(folder, 'jest', 'bin', 'jest.js'), '--listTests', '--json'], env, cwd: folder }, options)
    if (run.error) return { error: run.error }
    let files: string[] = []
    try { files = (JSON.parse(run.stdout.slice(run.stdout.indexOf('['))) as string[]).filter((f) => typeof f === 'string') } catch { return { error: 'jest listed no test files.' } }
    const tests: TestCase[] = []
    for (const abs of files.slice(0, 2000)) {
      const rel = abs.replace(/\\/g, '/').replace(`${folder.replace(/\\/g, '/')}/`, '')
      const text = await readFile(abs, 'utf8').catch(() => '')
      for (const found of scanTests(text, rel)) tests.push({ id: scannedId(found, rel), framework: 'jest', name: found.name, group: found.group || rel.replace(/^.*\//, ''), file: rel, line: found.line })
    }
    return tests
  }

  async run(requested: TestRunRequest): Promise<TestRunStart> {
    for (const run of this.active.values()) if (run.folder === requested.folder) return { ok: false, error: 'Tests are already running here.' }
    const ids = requested.scope.kind === 'ids' ? requested.scope.ids : []
    const known = this.discovered.get(normalizeFolder(requested.folder))
    const selection = await resolveSelection(requested.folder, known, ids, requested.wholeFiles)
    if (!selection.ok) return selection
    const request: TestRunRequest = requested.scope.kind === 'ids' ? { ...requested, tests: selection.tests, wholeFiles: selection.wholeFiles } : { ...requested, tests: requested.tests.filter((test) => known?.has(test.id)), wholeFiles: [] }
    const abort = new AbortController()
    this.active.set(request.runId, { folder: request.folder, abort })
    const job = this.execute(request, abort).finally(() => {
      this.active.delete(request.runId)
      this.runs.delete(job)
    })
    this.runs.add(job)
    return { ok: true }
  }

  cancel(runId: string): void {
    this.active.get(runId)?.abort.abort()
  }

  async closeAll(): Promise<void> {
    for (const run of this.active.values()) run.abort.abort()
    for (const discovery of this.discoveries) discovery.abort.abort()
    await Promise.all([...this.runs, ...[...this.discoveries].map((discovery) => discovery.settled)])
  }

  hasActive(): boolean {
    return this.active.size > 0
  }

  private async execute(request: TestRunRequest, abort: AbortController): Promise<void> {
    const { folder, runId } = request
    const dataDir = this.dataDir(folder)
    const all = request.scope.kind === 'all'
    let detection: Detection | null = null
    let failure = ''
    try {
      detection = await detectTests(folder)
      const python = await this.python()
      const frameworks = all ? detection.frameworks : [...new Set(request.tests.map((test) => test.framework))]
      if (!frameworks.length) failure = 'No tests were found in this project.'
      for (const framework of frameworks) {
        if (abort.signal.aborted) break
        const plans = this.plansFor(request, framework, detection, dataDir, all, python)
        for (const plan of plans) {
          const ok = await this.runPlan(request, plan, abort.signal)
          if (ok !== true) failure ||= ok
        }
      }
    } catch (error) {
      failure = (error as Error).message
    }
    const cancelled = abort.signal.aborted
    this.emit({ runId, done: { ok: !failure && !cancelled, cancelled, ...(failure ? { error: failure } : {}), coverage: request.coverage } })
  }

  private plansFor(request: TestRunRequest, framework: TestFramework, detection: Detection, dataDir: string, all: boolean, python: string): PlannedRun[] {
    const tests = request.tests.filter((test) => test.framework === framework)
    const base = { folder: request.folder, framework, tests, wholeFiles: request.wholeFiles, all, coverage: request.coverage, dataDir, node: this.node, python }
    if (framework !== 'dotnet') return [planRun(base)]
    const projects = new Set(tests.map((test) => test.project).filter(Boolean))
    const targets = all || !projects.size ? detection.dotnetTargets : detection.dotnetTargets.filter((target) => target.endsWith('.sln') || target.endsWith('.slnx') || projects.has(target.replace(/^.*\//, '').replace(/\.csproj$/i, '')))
    return (targets.length ? targets : detection.dotnetTargets).map((target, index) => planRun({ ...base, dotnetTarget: target, dataDir: join(dataDir, `p${index}`) }))
  }

  /** Runs one command and reads its report. Returns true, or the message a failed run should show. */
  private async runPlan(request: TestRunRequest, plan: PlannedRun, signal: AbortSignal): Promise<true | string> {
    if (plan.report.kind === 'trx') await rm(dirname(plan.report.path), { recursive: true, force: true }).catch(() => undefined)
    else await rm(plan.report.path, { force: true }).catch(() => undefined)
    if (plan.coverage) await rm(plan.coverage.dir, { recursive: true, force: true }).catch(() => undefined)
    await mkdir(join(plan.report.path, '..'), { recursive: true })
    this.emit({ runId: request.runId, note: plan.framework === 'dotnet' ? 'Building the tests' : 'Running the tests' })
    const release = plan.framework === 'dotnet' ? await acquireBuildLane(request.folder) : () => undefined
    let result
    try {
      result = await this.exec(plan, { signal, timeoutMs: RUN_TIMEOUT_MS })
    } finally {
      release()
    }
    if (result.cancelled) return true
    if (result.error) return result.error
    const texts = plan.report.kind === 'trx' ? await readReports(dirname(plan.report.path)) : await readFile(plan.report.path, 'utf8').then((text) => [text], () => [])
    if (!texts.length) return `The ${plan.framework} run produced no report.\n${errorText(result.stderr || result.stdout)}`
    const known = request.tests.map((test) => test.id)
    const parse = (text: string): TestResult[] => (plan.report.kind === 'trx' ? parseTrx(text, request.folder) : plan.report.kind === 'junit' ? parseJunit(text, known, request.folder) : parseJestJson(text, request.folder))
    const results = mergeResults(texts.flatMap(parse))
    this.publish(request, plan.framework, results)
    if (plan.coverage) await this.readCoverage(request.folder, plan)
    if (plan.report.kind === 'trx' && result.code && !results.some((test) => test.outcome === 'fail')) return `dotnet test exited with code ${result.code} but its reports list no failing test, so some test projects may not have run.\n${errorText(result.stderr || result.stdout)}`
    return true
  }

  private publish(request: TestRunRequest, framework: TestFramework, results: TestResult[]): void {
    const known = new Set(request.tests.map((test) => test.id))
    const found = results.filter((result) => !known.has(result.id)).map((result) => caseFromId(framework, result))
    if (found.length) this.remember(request.folder, found)
    if (found.length) this.emit({ runId: request.runId, found: found.slice(0, MAX_TESTS) })
    for (let at = 0; at < results.length; at += BATCH) this.emit({ runId: request.runId, results: results.slice(at, at + BATCH) })
  }

  private remember(folder: string, tests: TestCase[]): void {
    const known = this.discovered.get(normalizeFolder(folder))
    if (known) for (const test of tests) known.set(test.id, test)
  }

  private async readCoverage(folder: string, plan: PlannedRun): Promise<void> {
    if (!plan.coverage) return
    const files = await findFiles(plan.coverage.dir, plan.coverage.kind === 'cobertura' ? /^coverage\.cobertura\.xml$/ : /^lcov\.info$/)
    const merged: CoverageMap = new Map()
    for (const file of files) {
      const text = await readFile(file, 'utf8').catch(() => '')
      mergeCoverage(merged, plan.coverage.kind === 'cobertura' ? parseCobertura(text) : parseLcov(text))
    }
    const known = this.coverageByFolder.get(folder)
    this.coverageByFolder.set(folder, { map: known ? mergeCoverage(known.map, merged) : merged, at: Date.now() })
  }

  coverage(folder: string, path: string): TestCoverageResult {
    const known = this.coverageByFolder.get(folder)
    if (!known) return { ok: false, error: 'Run the tests with coverage on to see which lines they cover.' }
    return { ok: true, lines: coverageFor(known.map, path, folder), updatedAt: known.at }
  }
}

async function readReports(dir: string): Promise<string[]> {
  const names = (await readdir(dir).catch(() => [] as string[])).filter((name) => /\.trx$/i.test(name)).sort()
  const texts: string[] = []
  for (const name of names) texts.push(await readFile(join(dir, name), 'utf8').catch(() => ''))
  return texts.filter(Boolean)
}

const WORST: Record<TestResult['outcome'], number> = { fail: 2, pass: 1, skip: 0 }

export function mergeResults(results: readonly TestResult[]): TestResult[] {
  const byId = new Map<string, TestResult>()
  for (const result of results) {
    const known = byId.get(result.id)
    if (!known || WORST[result.outcome] > WORST[known.outcome]) byId.set(result.id, result)
  }
  return [...byId.values()]
}

async function findFiles(dir: string, pattern: RegExp, depth = 0): Promise<string[]> {
  const entries = await readdir(dir, { withFileTypes: true }).catch(() => [])
  const found: string[] = []
  for (const entry of entries) {
    if (entry.isFile() && pattern.test(entry.name)) found.push(join(dir, entry.name))
    else if (entry.isDirectory() && depth < 4) found.push(...await findFiles(join(dir, entry.name), pattern, depth + 1))
  }
  return found
}

export function caseFromId(framework: TestFramework, result: TestResult): TestCase {
  if (framework === 'dotnet') {
    const parts = result.id.split('.')
    return { id: result.id, framework, name: parts[parts.length - 1], group: parts.length > 1 ? parts[parts.length - 2] : '' }
  }
  const [file, rest = result.id] = result.id.split('::')
  const names = framework === 'pytest' ? result.id.split('::').slice(1) : rest.split(' > ')
  return { id: result.id, framework, name: names[names.length - 1] ?? result.id, group: names.slice(0, -1).join(framework === 'pytest' ? '::' : ' > ') || file.replace(/^.*\//, ''), file }
}
