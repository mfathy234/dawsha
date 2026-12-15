import { scanTests, scannedId, csharpNamespace } from '../../../shared/testScan'
import type { TestCase, TestOutcome, TestResult } from '../../../shared/testingIpc'

export type TestStatus = TestOutcome | 'run' | 'queued' | 'none'

export interface TestNode {
  kind: 'project' | 'group' | 'test'
  key: string
  label: string
  status: TestStatus
  children: TestNode[]
  /** Every test id under this node, for running the node. */
  ids: string[]
  test?: TestCase
  ms?: number
}

interface Entry { test: TestCase; origin: 'scan' | 'run' }

const RANK: Record<TestStatus, number> = { none: 0, skip: 1, pass: 2, queued: 3, run: 4, fail: 5 }
const worst = (a: TestStatus, b: TestStatus): TestStatus => (RANK[b] > RANK[a] ? b : a)
const FRAMEWORK_LABEL = { dotnet: 'C#', vitest: 'TypeScript', jest: 'JavaScript', pytest: 'Python' } as const

/** The tests the view knows (scanned first, then authoritative), their results and what is running. No DOM here. */
export class TestModel {
  private readonly entries = new Map<string, Entry>()
  private readonly results = new Map<string, TestResult>()
  private readonly pending = new Map<string, 'run' | 'queued'>()
  runId = ''
  refreshing = false
  note = ''
  error = ''
  /** Why the last automatic rerun ran what it ran. */
  rerunNote = ''
  /** Share of the active file's lines the last run covered, when known. */
  coveredPercent: number | null = null

  get count(): number {
    return this.entries.size
  }

  get running(): boolean {
    return this.runId !== ''
  }

  reset(): void {
    this.entries.clear()
    this.results.clear()
    this.pending.clear()
    this.runId = ''
    this.note = ''
    this.error = ''
    this.rerunNote = ''
    this.coveredPercent = null
  }

  tests(): TestCase[] {
    return [...this.entries.values()].map((entry) => entry.test)
  }

  get(id: string): TestCase | undefined {
    return this.entries.get(id)?.test
  }

  resultOf(id: string): TestResult | undefined {
    return this.results.get(id)
  }

  statusOf(id: string): TestStatus {
    return this.pending.get(id) ?? this.results.get(id)?.outcome ?? 'none'
  }

  /** The instant tier: what a file's text declares, replacing what an earlier scan of that file found. */
  setScanned(path: string, text: string): void {
    for (const [id, entry] of this.entries) if (entry.origin === 'scan' && entry.test.file === path) this.entries.delete(id)
    const namespace = /\.cs$/i.test(path) ? csharpNamespace(text) : ''
    const authoritative = new Set([...this.entries.values()].filter((entry) => entry.origin === 'run' && entry.test.file === path).map((entry) => `${entry.test.group}|${entry.test.name}`))
    for (const found of scanTests(text, path)) {
      if (authoritative.has(`${found.group}|${found.name}`)) continue
      const id = scannedId(found, path, namespace)
      if (this.entries.has(id)) continue
      this.entries.set(id, { origin: 'scan', test: { id, framework: found.framework, name: found.name, group: found.group || path.replace(/^.*\//, ''), file: path, line: found.line } })
    }
  }

  /** The authoritative tier: the runner's own list replaces everything it listed, and scanned rows it also lists. */
  setAuthoritative(tests: readonly TestCase[]): void {
    const listed = new Set(tests.map((test) => `${test.file ?? ''}|${test.name}`))
    for (const [id, entry] of this.entries) {
      if (entry.origin === 'run' || listed.has(`${entry.test.file ?? ''}|${entry.test.name}`)) this.entries.delete(id)
    }
    for (const test of tests) this.entries.set(test.id, { test, origin: 'run' })
  }

  addFound(tests: readonly TestCase[]): void {
    for (const test of tests) if (!this.entries.has(test.id)) this.entries.set(test.id, { test, origin: 'run' })
  }

  applyResults(results: readonly TestResult[]): void {
    for (const result of results) {
      this.results.set(result.id, result)
      this.pending.delete(result.id)
    }
  }

  begin(runId: string, ids: readonly string[]): void {
    this.runId = runId
    this.error = ''
    for (const id of ids) this.pending.set(id, 'queued')
  }

  /** Nothing in a finished run stays queued; what it never reported keeps its earlier result. */
  finish(): void {
    this.runId = ''
    this.pending.clear()
  }

  /** Every result of the last run that failed, with its test, for the Test results panel. */
  failures(): Array<{ test: TestCase; result: TestResult }> {
    const out: Array<{ test: TestCase; result: TestResult }> = []
    for (const result of this.results.values()) {
      const test = this.entries.get(result.id)?.test
      if (result.outcome === 'fail' && test) out.push({ test, result })
    }
    return out
  }

  failedIds(): string[] {
    return [...this.results.values()].filter((result) => result.outcome === 'fail' && this.entries.has(result.id)).map((result) => result.id)
  }

  summary(): { pass: number; fail: number; skip: number; total: number; ms: number; active: number } {
    let pass = 0, fail = 0, skip = 0, ms = 0
    for (const [id] of this.entries) {
      const result = this.results.get(id)
      if (!result) continue
      ms += result.ms
      if (result.outcome === 'pass') pass++
      else if (result.outcome === 'fail') fail++
      else skip++
    }
    return { pass, fail, skip, total: this.entries.size, ms, active: this.pending.size }
  }

  /** The tree the view draws: language, then class or file, then test. `filter` keeps tests whose name or group matches. */
  tree(filter = ''): TestNode[] {
    const needle = filter.trim().toLowerCase()
    const roots = new Map<string, TestNode>()
    for (const { test } of this.entries.values()) {
      if (needle && !`${test.name} ${test.group} ${test.file ?? ''}`.toLowerCase().includes(needle)) continue
      const rootKey = `${test.project ?? ''}|${test.framework}`
      let root = roots.get(rootKey)
      if (!root) {
        root = { kind: 'project', key: rootKey, label: `${test.project ?? test.file?.split('/')[0] ?? 'Tests'} (${FRAMEWORK_LABEL[test.framework]})`, status: 'none', children: [], ids: [] }
        if (!test.project && test.framework !== 'dotnet') root.label = `${FRAMEWORK_LABEL[test.framework]}`
        roots.set(rootKey, root)
      }
      const groupKey = `${rootKey}|${test.group || test.file || ''}`
      let group = root.children.find((child) => child.key === groupKey)
      if (!group) {
        group = { kind: 'group', key: groupKey, label: test.group || test.file || 'Tests', status: 'none', children: [], ids: [] }
        root.children.push(group)
      }
      const status = this.statusOf(test.id)
      group.children.push({ kind: 'test', key: test.id, label: test.name, status, children: [], ids: [test.id], test, ms: this.results.get(test.id)?.ms })
      for (const node of [group, root]) {
        node.ids.push(test.id)
        node.status = worst(node.status, status)
      }
    }
    const sortNodes = (nodes: TestNode[]): TestNode[] => nodes.sort((a, b) => (a.test?.line ?? 0) - (b.test?.line ?? 0) || a.label.localeCompare(b.label))
    const out = [...roots.values()].sort((a, b) => a.label.localeCompare(b.label))
    for (const root of out) {
      root.children.sort((a, b) => a.label.localeCompare(b.label))
      for (const group of root.children) sortNodes(group.children)
    }
    return out
  }

  /** The tests of a run over some ids, and the files whose every test is among them. */
  resolve(ids: readonly string[]): { tests: TestCase[]; wholeFiles: string[] } {
    const wanted = new Set(ids)
    const tests = this.tests().filter((test) => wanted.has(test.id))
    const files = new Set(tests.map((test) => test.file).filter((file): file is string => !!file))
    const wholeFiles = [...files].filter((file) => this.tests().filter((test) => test.file === file).every((test) => wanted.has(test.id)))
    return { tests, wholeFiles }
  }

  /** Tests declared in a project file, for "run this file" and rerun on save. */
  idsInFile(path: string): string[] {
    return this.tests().filter((test) => test.file === path).map((test) => test.id)
  }
}
