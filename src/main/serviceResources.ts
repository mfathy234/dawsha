import { execFile } from 'node:child_process'
import { constants } from 'node:fs'
import { lstat, open, readdir } from 'node:fs/promises'
import { dirname, isAbsolute, join } from 'node:path'
import { parseEnv, promisify } from 'node:util'
import { MAX_CONFIG_BYTES, MAX_CONFIG_ENTRIES } from '../shared/configParse'
import type { ServiceResources } from '../shared/serviceResources'
import { resolveExecutable } from './executables'
import { processTable } from './processSampler'

const windows = process.platform === 'win32'
const exec = promisify(execFile)
type Run = (file: string, args: string[]) => Promise<string>

const runLocal: Run = async (file, args) => {
  const executable = resolveExecutable(file, windows ? [] : ['/usr/local/bin', '/opt/homebrew/bin'])
  if (!executable || !isAbsolute(executable)) throw new Error('Local executable unavailable')
  const env: NodeJS.ProcessEnv = { ...process.env, LC_ALL: 'C' }
  for (const key of Object.keys(env)) {
    if (/^DOCKER_/i.test(key)) delete env[key]
  }
  const { stdout, stderr } = await exec(executable, args, {
    cwd: dirname(process.execPath), env, windowsHide: true, timeout: 5000, maxBuffer: 2 * 1024 * 1024
  })
  if (args[2] !== 'logs' || !stderr) return stdout
  // Docker timestamps both streams in UTC. Keep equal timestamps in stream order.
  return [stdout, stderr].flatMap(stream => stream.split('\n')).filter(Boolean)
    .sort((a, b) => a.slice(0, 30).localeCompare(b.slice(0, 30))).join('\n')
}

const dockerHost = windows ? 'npipe:////./pipe/docker_engine' : 'unix:///var/run/docker.sock'

export async function readContainerLog(id: unknown, run: Run = runLocal) {
  if (typeof id !== 'string' || !/^(?:[a-f0-9]{12}|[a-f0-9]{64})$/.test(id)) {
    return { output: '', error: 'Select a local container.' }
  }
  try {
    const output = await run(windows ? 'docker.exe' : 'docker',
      ['--host', dockerHost, 'logs', '--timestamps', '--tail', '250', id])
    return { output: output.slice(-131072) }
  } catch {
    return { output: '', error: 'Docker logs unavailable. Refresh containers or check the logging driver.' }
  }
}

export async function docker(run: Run = runLocal): Promise<Pick<ServiceResources, 'containers' | 'dockerError'>> {
  const host = dockerHost
  const format = '{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Ports}}'
  try {
    const output = await run(windows ? 'docker.exe' : 'docker', ['--host', host, 'ps', '--format', format])
    const containers = output.split(/\r?\n/).flatMap(line => {
      const [id, name, image, state, ports = ''] = line.split('\t')
      return id && name && image && state ? [{ id, name, image, state, ports }] : []
    })
    return { containers }
  } catch {
    return { containers: [], dockerError: 'Could not list local containers. Check that Docker is installed and running.' }
  }
}

// Emit the same columns as ps: PID, resident KiB and percent CPU.
const windowsMetrics = [
  "$ErrorActionPreference = 'Stop'",
  'Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object {',
  '  "$($_.IDProcess) $([long]($_.WorkingSet / 1024)) $($_.PercentProcessorTime)"',
  '}'
].join('\n')

async function tableMetrics(): Promise<ServiceResources['processes']> {
  const { rows, cpu } = await processTable.get()
  return rows.map(row => ({ pid: row.pid, memoryMB: Math.round(row.memoryBytes / 1048576), cpu: cpu.get(row.pid) ?? null }))
}

async function processMetrics(run: Run): Promise<ServiceResources['processes']> {
  const output = windows
    ? await run(join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe'),
      ['-NoProfile', '-NonInteractive', '-Command', windowsMetrics])
    : await run('/bin/ps', ['-axo', 'pid=,rss=,pcpu='])
  return output.split(/\r?\n/).flatMap(line => {
    const [pid, rss, cpu] = line.trim().split(/\s+/).map(Number)
    if (!Number.isSafeInteger(pid) || pid <= 0 || !Number.isFinite(rss) || rss < 0) return []
    return [{ pid, memoryMB: Math.round(rss / 1024), cpu: Number.isFinite(cpu) && cpu >= 0 ? cpu : null }]
  })
}

async function readKeys(path: string): Promise<string[]> {
  const before = await lstat(path)
  if (!before.isFile() || before.nlink !== 1 || before.size > MAX_CONFIG_BYTES) throw new Error('Skipped environment file')
  const handle = await open(path, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0))
  try {
    const info = await handle.stat()
    if (!info.isFile() || info.dev !== before.dev || info.ino !== before.ino || info.size > MAX_CONFIG_BYTES) {
      throw new Error('Environment file changed')
    }
    const buffer = Buffer.alloc(info.size)
    const { bytesRead } = await handle.read(buffer)
    if (bytesRead !== info.size) throw new Error('Incomplete environment file')
    return Object.keys(parseEnv(buffer.toString('utf8')))
      .filter(key => /^[A-Za-z_][A-Za-z0-9_.-]*$/.test(key))
      .slice(0, MAX_CONFIG_ENTRIES)
  } finally {
    await handle.close()
  }
}

async function environmentFiles(root: string | null): Promise<Pick<ServiceResources, 'environments' | 'envError'>> {
  const environments: ServiceResources['environments'] = []
  if (!root) return { environments, envError: 'Select a saved project to see environment keys.' }
  try {
    if (!(await lstat(root)).isDirectory()) return { environments, envError: 'Project folder unavailable.' }
    const files = (await readdir(root, { withFileTypes: true }))
      .filter(entry => entry.isFile() && /^\.env(?:\..+)?$/.test(entry.name))
      .map(entry => entry.name).sort()
    const limit = 32
    for (const file of files.slice(0, limit)) {
      const keys = await readKeys(join(root, file)).catch(() => null)
      if (keys) environments.push({ file, keys })
    }
    if (environments.length === files.length) return { environments }
  } catch {
    return { environments, envError: 'Could not read the project folder.' }
  }
  return { environments, envError: 'Some environment files could not be read or exceeded the scan limits.' }
}

/** The caller supplies a saved project root or null. Machine-wide inventories remain available without a project. */
export async function readServiceResources(root: string | null, run: Run = runLocal): Promise<ServiceResources> {
  const [containers, environment, processes] = await Promise.all([
    docker(run), environmentFiles(root), (run === runLocal ? tableMetrics() : processMetrics(run)).catch(() => [])
  ])
  return { ...containers, ...environment, processes }
}
