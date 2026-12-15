import { execFile, spawn, type ChildProcess } from 'node:child_process'
import { dirname, isAbsolute, join } from 'node:path'
import { createInterface } from 'node:readline'
import { promisify } from 'node:util'
import {
  cpuPercent, MAX_WATCHED_PIDS, parseDockerStats, parseLiveLine, parsePosixLive, parsePosixTable, parseWindowsTable,
  type LiveContainer, type LiveProcess, type LiveSnapshot, type TableRow
} from '../shared/processSample'
import { resolveExecutable } from './executables'

const windows = process.platform === 'win32'
const exec = promisify(execFile)
const SAMPLE_MS = 2000
const LEASE_MS = 6000
const TABLE_TTL_MS = 2000
const READ_TIMEOUT_MS = 6000
const POWERSHELL = join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe')

const TABLE_SCRIPT = `[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; @(Get-CimInstance Win32_Process | ForEach-Object { $c=[string]$_.CommandLine; if($c.Length -gt 300){$c=$c.Substring(0,300)}; [pscustomobject]@{ pid=[int]$_.ProcessId; ppid=[int]$_.ParentProcessId; name=[string]$_.Name; cmd=$c; started=$(if($_.CreationDate){([DateTimeOffset]$_.CreationDate).ToUnixTimeMilliseconds()}else{0}); mem=[double]$_.WorkingSetSize; cpu=[double](([uint64]$_.KernelModeTime + [uint64]$_.UserModeTime) / 10000) } }) | ConvertTo-Json -Compress`

/** Reads the PIDs the renderer sends on stdin and prints `pid workingSetKB cpuMs` per process, then `--`, every two seconds. */
const LIVE_SCRIPT = `
$ErrorActionPreference = 'SilentlyContinue'
$sync = [hashtable]::Synchronized(@{ ids = @() })
$rs = [runspacefactory]::CreateRunspace(); $rs.Open(); $rs.SessionStateProxy.SetVariable('sync', $sync)
$reader = [powershell]::Create(); $reader.Runspace = $rs
[void]$reader.AddScript({ while ($null -ne ($line = [Console]::In.ReadLine())) { $sync.ids = @($line -split '\\s+' | Where-Object { $_ -match '^\\d+$' } | ForEach-Object { [int]$_ }) } }).BeginInvoke()
while ($true) {
  $ids = @($sync.ids)
  if ($ids.Count) { Get-Process -Id $ids | ForEach-Object { "$($_.Id) $([long]($_.WorkingSet64 / 1KB)) $([long]$_.TotalProcessorTime.TotalMilliseconds)" } }
  '--'
  [Console]::Out.Flush()
  Start-Sleep -Seconds 2
}`

export type ReadTable = () => Promise<TableRow[]>

async function readNativeTable(): Promise<TableRow[]> {
  if (windows) {
    const { stdout } = await exec(POWERSHELL, ['-NoProfile', '-NonInteractive', '-Command', TABLE_SCRIPT], { windowsHide: true, timeout: READ_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024 })
    return parseWindowsTable(stdout)
  }
  const { stdout } = await exec('ps', ['-axo', 'pid=,ppid=,lstart=,rss=,time=,command='], {
    timeout: READ_TIMEOUT_MS, maxBuffer: 16 * 1024 * 1024, env: { ...process.env, LC_ALL: 'C' }
  })
  return parsePosixTable(stdout)
}

export interface ProcessTableSnapshot { at: number; rows: TableRow[]; cpu: Map<number, number | null> }

/**
 * The one process table in the app: a single CIM or ps read shared by the port scanner, the terminal activity
 * badge and the Services overview. Reads never overlap, and a repeat inside two seconds reuses the answer.
 */
export function createProcessTable(read: ReadTable = readNativeTable, now: () => number = Date.now, ttlMs = TABLE_TTL_MS) {
  let last: ProcessTableSnapshot | null = null
  let previous = new Map<number, { cpuMs: number; at: number; startedAt: number | null }>()
  let inflight: Promise<ProcessTableSnapshot> | null = null

  async function scan(): Promise<ProcessTableSnapshot> {
    const rows = await read()
    const at = now()
    const cpu = new Map<number, number | null>()
    const totals = new Map<number, { cpuMs: number; at: number; startedAt: number | null }>()
    for (const row of rows) {
      const before = previous.get(row.pid)
      cpu.set(row.pid, before && before.startedAt === row.startedAt ? cpuPercent(before, row.cpuMs, at) : null)
      if (row.cpuMs !== null) totals.set(row.pid, { cpuMs: row.cpuMs, at, startedAt: row.startedAt })
    }
    previous = totals
    last = { at, rows, cpu }
    return last
  }

  return {
    get(force = false): Promise<ProcessTableSnapshot> {
      if (inflight) return inflight
      if (!force && last && now() - last.at < ttlMs) return Promise.resolve(last)
      inflight = scan().finally(() => { inflight = null })
      return inflight
    }
  }
}

export const processTable = createProcessTable()

type Run = (file: string, args: string[]) => Promise<string>

const dockerHost = windows ? 'npipe:////./pipe/docker_engine' : 'unix:///var/run/docker.sock'
const dockerEnv = (): NodeJS.ProcessEnv => {
  const env: NodeJS.ProcessEnv = { ...process.env, LC_ALL: 'C' }
  for (const key of Object.keys(env)) if (/^DOCKER_/i.test(key)) delete env[key]
  return env
}

const posixLive: Run = async (file, args) => (await exec(file, args, { timeout: 4000, maxBuffer: 1024 * 1024 })).stdout

/**
 * Live CPU and memory for the PIDs and containers a view is showing. Nothing runs until a view asks, and the lease
 * ends everything a few seconds after the view stops asking: one PowerShell child on Windows, one `ps` per tick elsewhere,
 * and one streaming `docker stats` child for containers.
 */
export function createLiveSampler(run: Run = posixLive) {
  let pids: number[] = []
  let containers: string[] = []
  let snapshot: LiveSnapshot = { at: 0, processes: [], containers: [] }
  let lease: ReturnType<typeof setTimeout> | undefined
  let child: ChildProcess | undefined
  let tick: ReturnType<typeof setTimeout> | undefined
  let stats: ChildProcess | undefined
  let statsKey = ''
  let generation = 0
  const totals = new Map<number, { cpuMs: number; at: number }>()

  function publish(processes?: LiveProcess[], boxes?: LiveContainer[]): void {
    snapshot = { at: Date.now(), processes: processes ?? snapshot.processes, containers: boxes ?? snapshot.containers }
  }

  function startWindows(): void {
    if (child) return
    const proc = spawn(POWERSHELL, ['-NoProfile', '-NonInteractive', '-Command', LIVE_SCRIPT], { windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'] })
    child = proc
    proc.stdin?.on('error', () => {})
    proc.on('error', () => { if (child === proc) child = undefined })
    proc.once('close', () => { if (child === proc) child = undefined })
    let batch: LiveProcess[] = []
    createInterface({ input: proc.stdout! }).on('line', (line) => {
      if (line.trim() === '--') {
        publish(batch)
        batch = []
        return
      }
      const parsed = parseLiveLine(line)
      if (!parsed) return
      const at = Date.now()
      const cpu = cpuPercent(totals.get(parsed.pid), parsed.cpuMs, at)
      totals.set(parsed.pid, { cpuMs: parsed.cpuMs, at })
      batch.push({ pid: parsed.pid, memoryMB: Math.round(parsed.memoryKB / 1024), cpu })
    })
    sendPids()
  }

  function sendPids(): void {
    child?.stdin?.write(pids.join(' ') + '\n')
  }

  function loopPosix(): void {
    if (tick !== undefined) return
    const mine = generation
    const step = async (): Promise<void> => {
      tick = undefined
      if (mine !== generation) return
      if (pids.length) {
        try { publish(parsePosixLive(await run('ps', ['-o', 'pid=,rss=,pcpu=', '-p', pids.join(',')]))) } catch { publish([]) }
      }
      if (mine === generation) tick = setTimeout(() => void step(), SAMPLE_MS)
    }
    void step()
  }

  function startStats(): void {
    const key = containers.join(',')
    if (stats && statsKey === key) return
    stopStats()
    if (!containers.length) return
    const docker = resolveExecutable(windows ? 'docker.exe' : 'docker', windows ? [] : ['/usr/local/bin', '/opt/homebrew/bin'])
    if (!docker || !isAbsolute(docker)) return
    const proc = spawn(docker, ['--host', dockerHost, 'stats', '--format', '{{.ID}}\t{{.CPUPerc}}\t{{.MemUsage}}', ...containers],
      { cwd: dirname(process.execPath), env: dockerEnv(), windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] })
    stats = proc
    statsKey = key
    proc.on('error', () => { if (stats === proc) stats = undefined })
    proc.once('close', () => { if (stats === proc) stats = undefined })
    let batch: LiveContainer[] = []
    let last = 0
    createInterface({ input: proc.stdout! }).on('line', (line) => {
      const [row] = parseDockerStats(line)
      if (!row) return
      if (batch.some((c) => c.id === row.id) || (batch.length && Date.now() - last > 1500)) { publish(undefined, batch); batch = [] }
      batch.push(row)
      last = Date.now()
      if (batch.length >= containers.length) { publish(undefined, batch); batch = [] }
    })
  }

  function stopStats(): void {
    stats?.kill()
    stats = undefined
    statsKey = ''
  }

  function stop(): void {
    generation++
    clearTimeout(tick)
    tick = undefined
    child?.kill()
    child = undefined
    stopStats()
    totals.clear()
    snapshot = { at: 0, processes: [], containers: [] }
  }

  return {
    /** Starts or keeps sampling these PIDs and containers, renews the lease and returns the latest reading. */
    touch(wantedPids: readonly number[], wantedContainers: readonly string[]): LiveSnapshot {
      pids = [...new Set(wantedPids.filter((pid) => Number.isSafeInteger(pid) && pid > 0))].slice(0, MAX_WATCHED_PIDS)
      containers = [...new Set(wantedContainers.filter((id) => /^[a-f0-9]{12,64}$/.test(id)))].slice(0, MAX_WATCHED_PIDS)
      clearTimeout(lease)
      lease = setTimeout(stop, LEASE_MS)
      lease.unref?.()
      if (windows) { if (child) sendPids(); else startWindows() } else loopPosix()
      startStats()
      return snapshot
    },
    stop() { clearTimeout(lease); stop() },
    get active(): boolean { return !!child || tick !== undefined || !!stats }
  }
}

export const liveSampler = createLiveSampler()
