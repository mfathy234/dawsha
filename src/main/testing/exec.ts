import { testHook } from '../testHooks'
import { spawn, execFile } from 'node:child_process'
import { appendFile, copyFile, mkdir, readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import type { PlannedRun } from './plan'

export interface ExecResult {
  code: number | null
  stdout: string
  stderr: string
  error?: string
  cancelled?: boolean
}

export interface ExecOptions {
  signal: AbortSignal
  timeoutMs: number
  onData?: (text: string) => void
}

export type TestExec = (command: Pick<PlannedRun, 'program' | 'args' | 'env' | 'cwd'>, options: ExecOptions) => Promise<ExecResult>

const MAX_BUFFER = 8 * 1024 * 1024
const KILL_GRACE_MS = 2000

function killTree(pid: number | undefined, signal: 'SIGTERM' | 'SIGKILL' = 'SIGTERM'): void {
  if (!pid) return
  if (process.platform === 'win32') {
    execFile('taskkill', ['/PID', String(pid), '/T', '/F'], { windowsHide: true, timeout: 3000 }, () => undefined)
    return
  }
  try {
    process.kill(-pid, signal)
  } catch {
    try { process.kill(pid, signal) } catch { /* already gone */ }
  }
}

export const realExec: TestExec = (command, options) => new Promise((resolve) => {
  let stdout = ''
  let stderr = ''
  let settled = false
  let aborted = false
  let force: NodeJS.Timeout | undefined
  const child = spawn(command.program, command.args, { cwd: command.cwd, env: { ...process.env, ...command.env }, windowsHide: true, detached: process.platform !== 'win32', stdio: ['ignore', 'pipe', 'pipe'] })
  const finish = (result: ExecResult): void => {
    if (settled) return
    settled = true
    clearTimeout(timer)
    clearTimeout(force)
    options.signal.removeEventListener('abort', onAbort)
    resolve(result)
  }
  const onAbort = (): void => {
    if (aborted) return
    aborted = true
    killTree(child.pid)
    force = setTimeout(() => {
      killTree(child.pid, 'SIGKILL')
      finish({ code: null, stdout, stderr, cancelled: true })
    }, KILL_GRACE_MS)
  }
  const timer = setTimeout(() => {
    killTree(child.pid)
    finish({ code: null, stdout, stderr, error: 'The test run took too long and was stopped.' })
  }, options.timeoutMs)
  const take = (target: 'out' | 'err') => (chunk: Buffer): void => {
    const text = chunk.toString('utf8')
    if (target === 'out' && stdout.length < MAX_BUFFER) stdout += text
    if (target === 'err' && stderr.length < MAX_BUFFER) stderr += text
    options.onData?.(text)
  }
  child.stdout?.on('data', take('out'))
  child.stderr?.on('data', take('err'))
  child.on('error', (error) => finish({ code: null, stdout, stderr, error: (error as NodeJS.ErrnoException).code === 'ENOENT' ? `${command.program} was not found on this computer.` : error.message }))
  child.on('close', (code) => finish(aborted ? { code: null, stdout, stderr, cancelled: true } : { code, stdout, stderr }))
  if (options.signal.aborted) onAbort()
  else options.signal.addEventListener('abort', onAbort, { once: true })
})

const option = (args: readonly string[], name: string): string | undefined => {
  const at = args.findIndex((arg) => arg === name || arg.startsWith(`${name}=`))
  if (at < 0) return undefined
  return args[at].includes('=') && args[at].startsWith(`${name}=`) ? args[at].slice(name.length + 1) : args[at + 1]
}

const stubFile = (dir: string, name: string): Promise<string | null> => readFile(join(dir, name), 'utf8').then((text) => text, () => null)

async function place(dir: string, name: string, to: string): Promise<boolean> {
  await mkdir(dirname(to), { recursive: true })
  return copyFile(join(dir, name), to).then(() => true, () => false)
}

/** For tests: answers from fixture files in the folder named by DAWSHA_TEST_STUB, and logs every command to runs.log. */
export const stubExec = (dir: string): TestExec => async (command, options) => {
  const joined = [command.program, ...command.args].join(' ')
  await appendFile(join(dir, 'runs.log'), `${joined}\n`, 'utf8')
  const delay = Number((await stubFile(dir, 'delay-ms.txt'))?.trim() ?? 0)
  if (delay > 0) {
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, delay)
      options.signal.addEventListener('abort', () => { clearTimeout(timer); resolve() }, { once: true })
    })
    if (options.signal.aborted) return { code: null, stdout: '', stderr: '', cancelled: true }
  }
  const fail = await stubFile(dir, 'fail.txt')
  if (fail) return { code: 1, stdout: '', stderr: fail.trim() }
  const args = command.args
  if (args.includes('--list-tests')) return { code: 0, stdout: (await stubFile(dir, 'dotnet-list.txt')) ?? '', stderr: '' }
  if (args.includes('--collect-only')) return { code: 0, stdout: (await stubFile(dir, 'pytest-collect.txt')) ?? '', stderr: '' }
  if (args.includes('list') && args.includes('--json')) return { code: 0, stdout: (await stubFile(dir, 'vitest-list.json')) ?? '[]', stderr: '' }
  if (command.program === 'dotnet') {
    const results = option(args, '--results-directory')
    if (results) {
      await place(dir, 'dotnet.trx', join(results, 'run.trx'))
      if (args.includes('--collect')) await place(dir, 'dotnet.cobertura.xml', join(results, 'guid', 'coverage.cobertura.xml'))
    }
    return { code: 1, stdout: 'stub dotnet test', stderr: '' }
  }
  if (args.some((arg) => arg.includes('pytest'))) {
    const report = option(args, '--junitxml')
    if (report) await place(dir, 'pytest.xml', report)
    return { code: 1, stdout: 'stub pytest', stderr: '' }
  }
  const report = option(args, '--outputFile')
  if (report) await place(dir, 'vitest-results.json', report)
  const coverage = option(args, '--coverageDirectory') ?? option(args, '--coverage.reportsDirectory')
  if (coverage) await place(dir, 'lcov.info', join(coverage, 'lcov.info'))
  return { code: 1, stdout: 'stub script run', stderr: '' }
}

export const defaultExec = (): TestExec => (testHook('DAWSHA_TEST_STUB') ? stubExec(testHook('DAWSHA_TEST_STUB') as string) : realExec)
