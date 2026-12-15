import { testHook } from './testHooks'
import { execFile, spawn } from 'node:child_process'
import { appendFile, readFile, readdir } from 'node:fs/promises'
import { extname, join } from 'node:path'
import { detectProjects, displayCommand, isSkippedDir, type DepsCommand, type DepsProject } from '../shared/depsOutdated'
import { platformExecutableDirs, resolveExecutable } from './executables'

export interface DepsRun {
  code: number | null
  stdout: string
  stderr: string
  /** Set when the program could not start or ran out of time. */
  error?: string
}

export type DepsRunner = (command: DepsCommand, cwd: string, onData: (chunk: string) => void, abort: AbortSignal) => Promise<DepsRun>

const CHECK_TIMEOUT_MS = 120_000
const DOTNET_CHECK_TIMEOUT_MS = 300_000
const UPDATE_TIMEOUT_MS = 900_000
const MAX_CAPTURE = 8 * 1024 * 1024
const ANSI = /\u001b\[[0-9;?]*[A-Za-z]/g
const MANIFESTS = /^(package\.json|requirements\.txt|pyproject\.toml|.+\.(cs|fs|vb)proj)$/i
const MAX_DEPTH = 3
const MAX_DIRS = 400

export const programName = (program: DepsCommand['program']): string => (program === 'python' ? (process.platform === 'win32' ? 'python' : 'python3') : program)

function killTree(pid: number | undefined): void {
  if (!pid) return
  if (process.platform === 'win32') {
    execFile('taskkill', ['/PID', String(pid), '/T', '/F'], { windowsHide: true, timeout: 3000 }, () => undefined)
    return
  }
  try {
    process.kill(-pid, 'SIGTERM')
  } catch {
    try {
      process.kill(pid, 'SIGTERM')
    } catch {
      return
    }
  }
}

export const realRunner: DepsRunner = (command, cwd, onData, abort) => new Promise((resolve) => {
  const name = programName(command.program)
  const file = resolveExecutable(name, platformExecutableDirs())
  if (!file) {
    resolve({ code: null, stdout: '', stderr: '', error: `${name} was not found. Install it or add it to your PATH.` })
    return
  }
  const extension = extname(file).toLowerCase()
  const viaShell = extension === '.cmd' || extension === '.bat'
  const quote = (value: string): string => `"${value.replace(/"/g, '\\"')}"`
  const executable = viaShell ? (process.env.ComSpec ?? 'cmd.exe') : file
  const argv = viaShell ? ['/d', '/s', '/c', `"${quote(file)} ${command.args.map(quote).join(' ')}"`] : command.args
  let stdout = ''
  let stderr = ''
  let settled = false
  const checking = command.args[0] === 'outdated' || command.args.includes('--outdated') || command.args.includes('--outdated=true') || (command.args.includes('list') && command.args.includes('pip'))
  const timeoutMs = checking ? (command.program === 'dotnet' ? DOTNET_CHECK_TIMEOUT_MS : CHECK_TIMEOUT_MS) : UPDATE_TIMEOUT_MS
  const child = spawn(executable, argv, { cwd, env: { ...process.env, NO_COLOR: '1', FORCE_COLOR: '0', npm_config_update_notifier: 'false', npm_config_fund: 'false' }, windowsHide: true, windowsVerbatimArguments: viaShell, stdio: ['ignore', 'pipe', 'pipe'], detached: process.platform !== 'win32' })
  const finish = (run: DepsRun): void => {
    if (settled) return
    settled = true
    clearTimeout(timer)
    abort.removeEventListener('abort', onAbort)
    resolve(run)
  }
  const timer = setTimeout(() => {
    killTree(child.pid)
    finish({ code: null, stdout, stderr, error: 'The command took too long and was stopped.' })
  }, timeoutMs)
  const onAbort = (): void => {
    killTree(child.pid)
    finish({ code: null, stdout, stderr, error: 'Stopped.' })
  }
  if (abort.aborted) onAbort()
  else abort.addEventListener('abort', onAbort, { once: true })
  const take = (target: 'out' | 'err') => (chunk: Buffer): void => {
    const text = chunk.toString('utf8').replace(ANSI, '')
    if (target === 'out' && stdout.length < MAX_CAPTURE) stdout += text
    if (target === 'err' && stderr.length < MAX_CAPTURE) stderr += text
    onData(text)
  }
  child.stdout?.on('data', take('out'))
  child.stderr?.on('data', take('err'))
  child.on('error', (error) => finish({ code: null, stdout, stderr, error: error.message }))
  child.on('close', (code) => finish({ code, stdout, stderr }))
})

/** For tests: answers from files in the folder named by DAWSHA_DEPS_STUB instead of running a package manager. */
export const stubRunner = (dir: string): DepsRunner => async (command, _cwd, onData) => {
  const line = displayCommand(command)
  const kind = command.args.includes('--outdated') || command.args[0] === 'outdated' || command.args.includes('list') ? 'check' : 'update'
  if (kind === 'check') {
    const stdout = await readFile(join(dir, `check-${command.program}.txt`), 'utf8').catch(() => '')
    if (stdout.startsWith('FAIL:')) return { code: 1, stdout: '', stderr: stdout.slice(5).trim() }
    return { code: command.program === 'dotnet' || command.program === 'python' ? 0 : stdout.trim() && stdout.trim() !== '{}' ? 1 : 0, stdout, stderr: '' }
  }
  await appendFile(join(dir, 'updates.log'), `${line}\n`, 'utf8')
  const fail = await readFile(join(dir, 'update-fail.txt'), 'utf8').then(() => true, () => false)
  const text = fail ? `stub: ${line}\nstub: the install failed\n` : `stub: ${line}\nadded 1 package, changed 1 package\n`
  onData(text)
  return { code: fail ? 1 : 0, stdout: text, stderr: '' }
}

export const defaultRunner = (): DepsRunner => (testHook('DAWSHA_DEPS_STUB') ? stubRunner(testHook('DAWSHA_DEPS_STUB') as string) : realRunner)

export async function detectProjectsIn(root: string): Promise<DepsProject[]> {
  const files: string[] = []
  const queue: Array<{ dir: string; rel: string; depth: number }> = [{ dir: root, rel: '', depth: 0 }]
  let visited = 0
  while (queue.length > 0 && visited < MAX_DIRS) {
    const { dir, rel, depth } = queue.shift() as { dir: string; rel: string; depth: number }
    visited++
    const entries = await readdir(dir, { withFileTypes: true }).catch(() => [])
    for (const entry of entries) {
      if (entry.isSymbolicLink()) continue
      const path = rel === '' ? entry.name : `${rel}/${entry.name}`
      if (entry.isDirectory()) {
        if (depth < MAX_DEPTH && !isSkippedDir(entry.name)) queue.push({ dir: join(dir, entry.name), rel: path, depth: depth + 1 })
      } else if (entry.isFile()) {
        files.push(path)
      }
    }
  }
  return detectProjects(files.filter((path) => MANIFESTS.test(path.slice(path.lastIndexOf('/') + 1)) || /(^|\/)(pnpm-lock\.yaml|yarn\.lock)$/.test(path) || /(^|\/)requirements\.txt$/.test(path)))
}
