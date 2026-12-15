import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { processTable } from './processSampler'
import { buildDevPorts, conflictsOf, descendantsOf, lineageOf, parseLsof, parseNetstat, parsePs, parseSs, parseWindowsProcesses, portInUse, stoppable, type DevPortsResult, type Listener, type PortWish, type ProcInfo, type PtyRoot, type StopPortResult } from '../shared/devPorts'

const execRun = promisify(execFile)
type Run = (file: string, args: string[], options?: Record<string, unknown>) => Promise<{ stdout: string }>
const SCAN_TIMEOUT_MS = 6000
const TABLE_MAX_AGE_MS = 60_000
const CACHE_MS = 2000
const KILL_GRACE_MS = 2000
const UNKNOWN_RETRY_MS = 15_000
const MAX_PID = 2 ** 31 - 1
export const PROCESS_CHANGED = 'That process has changed, refresh and try again.'
const MAX_WISHES = 32
const OUTPUT_HINT = /in\s*use|already|EADDRINUSE|taken|busy/i

const WINDOWS_SCRIPT = `[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; @(Get-CimInstance Win32_Process | ForEach-Object { $c=[string]$_.CommandLine; if($c.Length -gt 300){$c=$c.Substring(0,300)}; [pscustomobject]@{ pid=[int]$_.ProcessId; ppid=[int]$_.ParentProcessId; name=[string]$_.Name; cmd=$c; started=$(if($_.CreationDate){([DateTimeOffset]$_.CreationDate).ToUnixTimeMilliseconds()}else{0}) } }) | ConvertTo-Json -Compress`

export interface DevPortsDeps {
  roots(): PtyRoot[]
  runs?(): import('../shared/devPorts').RunPortRoot[]
  selfPid?: number
  platform?: NodeJS.Platform
  now?: () => number
  selfParentPid?: number
  run?: Run
  kill?: (pid: number, signal: NodeJS.Signals | 0) => void
  graceMs?: number
}

async function readListeners(platform: NodeJS.Platform, run: Run): Promise<Listener[]> {
  if (platform === 'win32') {
    const { stdout } = await run('netstat', ['-ano'], { windowsHide: true, timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
    return parseNetstat(stdout)
  }
  let lsofError: unknown = null
  let rows: Listener[] = []
  try {
    const { stdout } = await run('lsof', ['-nP', '-iTCP', '-sTCP:LISTEN'], { timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
    rows = parseLsof(stdout)
  } catch (error) {
    // lsof exits 1 with no rows when nothing listens; any other failure (a missing binary) is kept in case ss cannot help either.
    if ((error as { code?: unknown }).code === 1) rows = parseLsof(String((error as { stdout?: unknown }).stdout ?? ''))
    else lsofError = error
  }
  if (rows.length > 0) return rows
  if (platform !== 'linux') {
    if (lsofError) throw lsofError
    return rows
  }
  const { stdout } = await run('ss', ['-ltnpH'], { timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
  return parseSs(stdout)
}

async function readProcesses(platform: NodeJS.Platform, run: Run | null): Promise<ProcInfo[]> {
  if (!run) {
    const { rows } = await processTable.get()
    return rows.map(row => ({ pid: row.pid, ppid: row.ppid, name: row.name, command: row.command, startedAt: row.startedAt }))
  }
  if (platform === 'win32') {
    const { stdout } = await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', WINDOWS_SCRIPT], { windowsHide: true, timeout: SCAN_TIMEOUT_MS, maxBuffer: 8 * 1024 * 1024 })
    return parseWindowsProcesses(stdout)
  }
  const { stdout } = await run('ps', ['-axo', 'pid=,ppid=,lstart=,command='], { timeout: SCAN_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024, env: { ...process.env, LC_ALL: 'C' } })
  return parsePs(stdout)
}

/**
 * Reads the listening TCP ports on demand. The cheap listener read runs on every scan; the process table (one more child process) is
 * reread when a listener's pid is new to it, a still-unknown pid is retried every 15 seconds, or it is a minute old. Scans never overlap
 * (a forced read waits for the running one and then scans again) and a repeat inside two seconds reuses the answer.
 */
export function createDevPorts(deps: DevPortsDeps) {
  const platform = deps.platform ?? process.platform
  const selfPid = deps.selfPid ?? process.pid
  const selfParentPid = deps.selfParentPid ?? process.ppid
  const now = deps.now ?? Date.now
  const run = deps.run ?? (execRun as Run)
  const killProcess = deps.kill ?? ((pid: number, signal: NodeJS.Signals | 0) => { process.kill(pid, signal) })
  const graceMs = deps.graceMs ?? KILL_GRACE_MS
  let table: { at: number; rows: ProcInfo[] } = { at: 0, rows: [] }
  let missing = new Set<number>()
  let last: { at: number; result: DevPortsResult } | null = null
  let inflight: Promise<DevPortsResult> | null = null
  let wishes: PortWish[] = []

  async function scan(freshTable: boolean): Promise<DevPortsResult> {
    try {
      const listeners = await readListeners(platform, run)
      const known = new Set(table.rows.map(row => row.pid))
      const unknown = listeners.filter(listener => !known.has(listener.pid))
      const age = now() - table.at
      const reread = freshTable || age > TABLE_MAX_AGE_MS || unknown.some(listener => !missing.has(listener.pid)) || (unknown.length > 0 && age >= UNKNOWN_RETRY_MS)
      if (reread) {
        table = { at: now(), rows: await readProcesses(platform, deps.run ?? null) }
        const afterRead = new Set(table.rows.map(row => row.pid))
        missing = new Set(listeners.filter(listener => !afterRead.has(listener.pid)).map(listener => listener.pid))
      }
      const ports = buildDevPorts({ listeners, processes: table.rows, roots: deps.roots(), runs: deps.runs?.(), selfPid })
      const at = now()
      wishes = wishes.filter(wish => at - wish.at < 10 * 60_000)
      return { ok: true, at, ports, conflicts: conflictsOf(wishes, ports, at) }
    } catch (error) {
      return { ok: false, error: platform === 'win32' ? 'Windows did not let Dawsha read the open ports.' : `Could not read the open ports (${(error as Error).message.split('\n')[0]}).` }
    }
  }

  async function read(force = false, freshTable = false): Promise<DevPortsResult> {
    if (force) { while (inflight) await inflight } else if (inflight) return inflight
    if (!force && last && now() - last.at < CACHE_MS) return last.result
    inflight = scan(freshTable).then(result => { last = { at: now(), result }; return result }).finally(() => { inflight = null })
    return inflight
  }

  /** Watches terminal output for an address-in-use message; cheap enough for every chunk. */
  function noteOutput(tabId: string, data: string): void {
    if (data.length > 8000 || !OUTPUT_HINT.test(data)) return
    const port = portInUse(data)
    if (port === null) return
    wishes = [{ tabId, port, at: now() }, ...wishes.filter(wish => !(wish.tabId === tabId && wish.port === port))].slice(0, MAX_WISHES)
  }

  const alive = (pid: number): boolean => {
    try { killProcess(pid, 0); return true } catch { return false }
  }

  async function killPosix(pid: number, protectedPids: ReadonlySet<number>): Promise<void> {
    const all = [...descendantsOf(pid, table.rows), pid].filter(target => !protectedPids.has(target))
    for (const target of all) { try { killProcess(target, 'SIGTERM') } catch { /* already gone */ } }
    await new Promise(resolve => setTimeout(resolve, graceMs))
    for (const target of all) { if (alive(target)) { try { killProcess(target, 'SIGKILL') } catch { /* already gone */ } } }
  }

  /** Stops what holds a port, only when a scan with a freshly read process table still lists that same process (pid and start time) on that port. */
  async function stop(pid: unknown, port: unknown, startedAt?: unknown): Promise<StopPortResult> {
    if (typeof pid !== 'number' || !Number.isInteger(pid) || pid < 1 || pid > MAX_PID) return { ok: false, error: 'Invalid request.' }
    if (typeof port !== 'number' || !Number.isInteger(port) || port < 1 || port > 65535) return { ok: false, error: 'Invalid request.' }
    if (startedAt !== null && startedAt !== undefined && (typeof startedAt !== 'number' || !Number.isFinite(startedAt))) return { ok: false, error: 'Invalid request.' }
    const result = await read(true, true)
    if (!result.ok) return { ok: false, error: result.error }
    const entry = result.ports.find(item => item.pid === pid && item.port === port)
    if (!entry) return { ok: false, error: 'That port is no longer in use.' }
    if (entry.startedAt !== (startedAt ?? null)) return { ok: false, error: PROCESS_CHANGED }
    const byPid = new Map(table.rows.map(row => [row.pid, row]))
    const protectedPids = new Set([...lineageOf(selfPid, byPid), selfPid, selfParentPid])
    if (!stoppable(entry, selfPid, [...protectedPids])) return { ok: false, error: 'Dawsha does not stop this process.' }
    try {
      if (platform === 'win32') await run('taskkill', ['/PID', String(entry.pid), '/T', '/F'], { windowsHide: true, timeout: 5000 })
      else await killPosix(entry.pid, protectedPids)
    } catch (error) {
      return { ok: false, error: `Could not stop ${entry.name}: ${(error as Error).message.split('\n')[0]}` }
    }
    last = null
    return { ok: true }
  }

  return { read, stop, noteOutput }
}

export type DevPortsService = ReturnType<typeof createDevPorts>
