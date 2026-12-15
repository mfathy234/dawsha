import { access } from 'node:fs/promises'
import { isAbsolute, join } from 'node:path'
import type { DebugTestTarget } from '../../shared/debug'
import type { ResolvedConfig } from './configs'

const escapeRegex = (text: string): string => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

const RUNNERS = {
  vitest: { program: 'node_modules/vitest/vitest.mjs', args: (file: string, name: string): string[] => ['run', file, '-t', escapeRegex(name), '--pool=forks', '--no-file-parallelism'] },
  jest: { program: 'node_modules/jest/bin/jest.js', args: (file: string, name: string): string[] => [file, '-t', escapeRegex(name), '--runInBand'] }
} as const

/** The run configuration for debugging one test of a JavaScript file: the runner's own script under the debugger, filtered to that test. */
/** A test file is a path inside the project: not absolute, no parent steps, and never something the runner could read as an option. */
export const isSafeTestFile = (file: string): boolean => file.length > 0 && !file.startsWith('-') && !file.includes('..') && !isAbsolute(file) && !/^[\\/]|^[a-zA-Z]:/.test(file)

export async function testDebugConfig(root: string, target: DebugTestTarget): Promise<ResolvedConfig | string> {
  if (!isSafeTestFile(target.file)) return 'That test file is not inside this project.'
  const runner = RUNNERS[target.framework]
  try { await access(join(root, runner.program)) } catch { return `${target.framework} is not installed in this project's node_modules, so its tests cannot be debugged.` }
  return {
    id: `test#${target.framework}#${target.file}#${target.name}`,
    name: `Debug ${target.name}`,
    app: target.name,
    group: 'Tests',
    groupShort: 'Test',
    kind: 'node',
    source: target.file,
    cwd: '.',
    canDebug: true,
    canHot: false,
    custom: false,
    command: 'node',
    args: '',
    env: {},
    appArgs: [],
    testLaunch: { program: runner.program, args: runner.args(target.file, target.name) }
  }
}
