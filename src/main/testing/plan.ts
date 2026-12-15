import { join } from 'node:path'
import { isSafeTestFile } from '../debug/testConfig'
import type { TestCase, TestFramework } from '../../shared/testingIpc'

export interface PlanInput {
  folder: string
  framework: TestFramework
  tests: readonly TestCase[]
  wholeFiles: readonly string[]
  all: boolean
  coverage: boolean
  /** A private folder for this project's reports, coverage and build output. */
  dataDir: string
  node: string
  python?: string
  dotnetTarget?: string
}

export interface PlannedRun {
  framework: TestFramework
  program: string
  args: string[]
  env: Record<string, string>
  cwd: string
  report: { kind: 'trx' | 'jest' | 'junit' | 'none'; path: string }
  coverage?: { kind: 'cobertura' | 'lcov'; dir: string }
}

const safeName = (id: string): boolean => /^[\w.+`<>,\- ]+$/.test(id.replace(/\(.*$/, ''))
const safeFile = (file: string | undefined): file is string => !!file && isSafeTestFile(file)
const escapeRegex = (text: string): string => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

export function nodeBin(folder: string, ...parts: string[]): string {
  return join(folder, 'node_modules', ...parts)
}

export function planRun(input: PlanInput): PlannedRun {
  if (input.framework === 'dotnet') return planDotnet(input)
  if (input.framework === 'pytest') return planPytest(input)
  return planScript(input)
}

function planDotnet(input: PlanInput): PlannedRun {
  const results = join(input.dataDir, 'results')
  const args = ['test']
  if (input.dotnetTarget) args.push(input.dotnetTarget)
  args.push('--artifacts-path', join(input.dataDir, 'artifacts'), '--results-directory', results, '--logger', 'trx;LogFilePrefix=run', '--nologo')
  const ids = input.tests.map((test) => test.id).filter(safeName)
  if (!input.all && ids.length) args.push('--filter', ids.map((id) => `FullyQualifiedName~${id}`).join('|'))
  if (input.coverage) args.push('--collect', 'XPlat Code Coverage')
  return {
    framework: 'dotnet', program: 'dotnet', args, env: { DOTNET_CLI_UI_LANGUAGE: 'en', DOTNET_NOLOGO: '1' }, cwd: input.folder,
    report: { kind: 'trx', path: join(results, 'run.trx') },
    ...(input.coverage ? { coverage: { kind: 'cobertura' as const, dir: results } } : {})
  }
}

function planPytest(input: PlanInput): PlannedRun {
  const report = join(input.dataDir, 'pytest.xml')
  const args = ['-m', 'pytest', '-q', `--junitxml=${report}`, '-p', 'no:cacheprovider']
  if (!input.all) {
    const ids = input.tests.map((test) => test.id).filter((id) => isSafeTestFile(id.split('::')[0]))
    if (ids.length) args.push('--', ...ids)
  }
  return { framework: 'pytest', program: input.python ?? 'python', args, env: { PYTHONUNBUFFERED: '1' }, cwd: input.folder, report: { kind: 'junit', path: report } }
}

function planScript(input: PlanInput): PlannedRun {
  const jest = input.framework === 'jest'
  const report = join(input.dataDir, 'script.json')
  const bin = jest ? nodeBin(input.folder, 'jest', 'bin', 'jest.js') : nodeBin(input.folder, 'vitest', 'vitest.mjs')
  const covDir = join(input.dataDir, 'coverage')
  const args = jest ? [bin, '--json', `--outputFile=${report}`, '--colors=false'] : [bin, 'run', '--reporter=json', `--outputFile=${report}`, '--color=false']
  if (!input.all) {
    const files = [...new Set(input.tests.map((test) => test.file).filter(safeFile))]
    args.push(...files)
    const partial = files.some((file) => !input.wholeFiles.includes(file))
    if (partial && input.tests.length) args.push('-t', input.tests.map((test) => escapeRegex(test.name)).join('|'))
  }
  if (input.coverage) args.push(...(jest ? ['--coverage', '--coverageReporters=lcov', `--coverageDirectory=${covDir}`] : ['--coverage.enabled', '--coverage.reporter=lcov', `--coverage.reportsDirectory=${covDir}`]))
  return {
    framework: input.framework, program: input.node, args, env: { ELECTRON_RUN_AS_NODE: '1', CI: '1', FORCE_COLOR: '0' }, cwd: input.folder,
    report: { kind: 'jest', path: report },
    ...(input.coverage ? { coverage: { kind: 'lcov' as const, dir: covDir } } : {})
  }
}

/** Splits a selection by framework, as one run command per framework present. */
export function frameworksOf(tests: readonly TestCase[]): TestFramework[] {
  return [...new Set(tests.map((test) => test.framework))]
}
