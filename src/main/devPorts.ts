import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { buildDevPorts, conflictsOf, descendantsOf, parseLsof, parseNetstat, parsePs, parseSs, parseWindowsProcesses, portInUse, stoppable, type DevPortsResult, type Listener, type PortWish, type ProcInfo, type PtyRoot, type StopPortResult } from '../shared/devPorts'

const run = promisify(execFile)
const SCAN_TIMEOUT_MS = 6000
const TABLE_MAX_AGE_MS = 60_000
const CACHE_MS = 2000
const KILL_GRACE_MS = 2000
const MAX_WISHES = 32
const OUTPUT_HINT = /in\s*use|already|EADDRINUSE|taken|busy/i

const WINDOWS_SCRIPT = `[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; @(Get-CimInstance Win32_Process | ForEach-Object { $c=[string]$_.CommandLine; if($c.Length -gt 300){$c=$c.Substring(0,300)}; [pscustomobject]@{ pid=[int]$_.ProcessId; ppid=[int]$_.ParentProcessId; name=[string]$_.Name; cmd=$c; started=$(if($_.CreationDate){([DateTimeOffset]$_.CreationDate).ToUnixTimeMilliseconds()}else{0}) } }) | ConvertTo-Json -Compress`

export interface DevPortsDeps {
  roots(): PtyRoot[]
  selfPid?: number
  platform?: NodeJS.Platform
  now?: () => number
}

async function readListeners(platform: NodeJS.Platform): Promise<Listener[]> {
  if (platform === 'win32') {
    const { stdout } = await run('netstat', ['-ano'], { windowsHide: true, timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
    return parseNetstat(stdout)
  }
  try {
    const { stdout } = await run('lsof', ['-nP', '-iTCP', '-sTCP:LISTEN'], { timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
    return parseLsof(stdout)
  } catch (error) {
    const code = (error as { code?: unknown; stdout?: unknown }).code
    // lsof exits 1 with no rows when nothing listens; a missing binary falls back to ss.
    if (code === 1) return parseLsof(String((error as { stdout?: unknown }).stdout ?? ''))
    if (platform !== 'linux') throw error
    const { stdout } = await run('ss', ['-ltnpH'], { timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
    return parseSs(stdout)
  }
}

async function readProcesses(platform: NodeJS.Platform): Promise<ProcInfo[]> {
  if (platform === 'win32') {
    const { stdout } = await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', WINDOWS_SCRIPT], { windowsHide: true, timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
    return parseWindowsProcesses(stdout)
  }
  const { stdout } = await run('ps', ['-axo', 'pid=,ppid=,lstart=,command='], { timeout: SCAN_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024, env: { ...process.env, LC_ALL: 'C' } })
  return parsePs(stdout)
}

/**
 * Reads the listening TCP ports on demand. The cheap listener read runs on every scan; the process table (one more child process) is
 * reread only when a listener's process is missing from the last one or it is a minute old. Scans never overlap and a repeat inside two seconds reuses the answer.
 */
export function createDevPorts(deps: DevPortsDeps) {
  const platform = deps.platform ?? process.platform
  const selfPid = deps.selfPid ?? process.pid
  const now = deps.now ?? Date.now
  let table: { at: number; rows: ProcInfo[] } = { at: 0, rows: [] }
  let last: { at: number; result: DevPortsResult } | null = null
  let inflight: Promise<DevPortsResult> | null = null
  let wishes: PortWish[] = []

  async function scan(): Promise<DevPortsResult> {
    try {
      const listeners = await readListeners(platform)
      const known = new Set(table.rows.map(row => row.pid))
      const stale = now() - table.at > TABLE_MAX_AGE_MS
      if (stale || listeners.some(listener => !known.has(listener.pid))) table = { at: now(), rows: await readProcesses(platform) }
      const ports = buildDevPorts({ listeners, processes: table.rows, roots: deps.roots(), selfPid })
      const at = now()
      wishes = wishes.filter(wish => at - wish.at < 10 * 60_000)
      return { ok: true, at, ports, conflicts: conflictsOf(wishes, ports, at) }
    } catch (error) {
      return { ok: false, error: platform === 'win32' ? 'Windows did not let Dawsha read the open ports.' : `Could not read the open ports (${(error as Error).message.split('\n')[0]}).` }
    }
  }

  async function read(force = false): Promise<DevPortsResult> {
    if (inflight) return inflight
    if (!force && last && now() - last.at < CACHE_MS) return last.result
    inflight = scan().then(result => { last = { at: now(), result }; return result }).finally(() => { inflight = null })
    return inflight
  }

  /** Watches terminal output for an address-in-use message; cheap enough for every chunk. */
  function noteOutput(tabId: string, data: string): void {
    if (data.length > 8000 || !OUTPUT_HINT.test(data)) return
    const port = portInUse(data)
    if (port === null) return
    wishes = [{ tabId, port, at: now() }, ...wishes.filter(wish => !(wish.tabId === tabId && wish.port === port))].slice(0, MAX_WISHES)
  }

  /** Stops what holds a port, only when a fresh scan still lists that pid on that port. */
  async function stop(pid: unknown, port: unknown): Promise<StopPortResult> {
    if (!Number.isInteger(pid) || !Number.isInteger(port)) return { ok: false, error: 'Invalid request.' }
    const result = await read(true)
    if (!result.ok) return { ok: false, error: result.error }
    const entry = result.ports.find(item => item.pid === pid && item.port === port)
    if (!entry) return { ok: false, error: 'That port is no longer in use.' }
    if (!stoppable(entry, selfPid, process.ppid)) return { ok: false, error: 'Dawsha does not stop this process.' }
    try {
      if (platform === 'win32') await run('taskkill', ['/PID', String(entry.pid), '/T', '/F'], { windowsHide: true, timeout: 5000 })
      else await killPosix(entry.pid, table.rows)
    } catch (error) {
      return { ok: false, error: `Could not stop ${entry.name}: ${(error as Error).message.split('\n')[0]}` }
    }
    last = null
    return { ok: true }
  }

  return { read, stop, noteOutput }
}

const alive = (pid: number): boolean => {
  try { process.kill(pid, 0); return true } catch { return false }
}

async function killPosix(pid: number, rows: readonly ProcInfo[]): Promise<void> {
  const all = [...descendantsOf(pid, rows), pid]
  for (const target of all) { try { process.kill(target, 'SIGTERM') } catch { /* already gone */ } }
  await new Promise(resolve => setTimeout(resolve, KILL_GRACE_MS))
  for (const target of all) { if (alive(target)) { try { process.kill(target, 'SIGKILL') } catch { /* already gone */ } } }
}

export type DevPortsService = ReturnType<typeof createDevPorts>
