import { mkdir, open, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { parseCounterCsv, foldSamples, type CounterSample } from '../../shared/dotnetCounters'
import { diffHeaps, parseGcdumpReport, type HeapReport } from '../../shared/gcdumpReport'
import { parseSpeedscope, type FlameData, type SpeedscopeFile } from '../../shared/speedscope'
import type { CounterRead, HeapInfo, OpenTrace, ProfilerProcess, ProfilerResult, ProfilerStatus, ProfilerToolName, TraceInfo } from '../../shared/profilerIpc'
import { PROFILER_TOOLS } from '../../shared/profilerIpc'
import type { ProfilerBackend, RunningTool } from './backend'

const COUNTER_LEASE_MS = 10000
const KEEP_TRACES = 10
const KEEP_HEAPS = 10
const MAX_TRACE_BYTES = 400 * 1024 * 1024
const MAX_COUNTER_SAMPLES = 300
const TRACE_FILE = /^trace-(\d+)-([\w.-]+)\.speedscope\.json$/
const HEAP_FILE = /^heap-(\d+)-(\d+)-([\w.-]+)\.report\.txt$/

const safe = (text: string): string => text.replace(/[^\w.-]/g, '_').slice(0, 40) || 'app'
const message = (error: unknown): string => (error as Error).message

interface CounterRun {
  tool: RunningTool
  file: string
  offset: number
  seq: number
  samples: CounterSample[]
  lease: NodeJS.Timeout
  error?: string
  exited: boolean
}

interface Recording {
  tool: RunningTool
  file: string
  pid: number
  name: string
  startedAt: number
}

/** Owns the profiler's child processes. Counters stop with their lease, and nothing is started until a view asks. */
export class ProfilerService {
  private counters: CounterRun | null = null
  private recording: Recording | null = null
  private ready: Promise<void> | null = null
  private reports = new Map<string, HeapReport>()

  constructor(private readonly backend: ProfilerBackend, private readonly dir: string, private readonly now: () => number = Date.now) {}

  private ensureDir(): Promise<void> {
    this.ready ??= mkdir(this.dir, { recursive: true }).then(() => undefined)
    return this.ready
  }

  async status(): Promise<ProfilerStatus> {
    const found = await this.backend.detect()
    const tools = Object.fromEntries(PROFILER_TOOLS.map((tool) => [tool, found.tools[tool]])) as ProfilerStatus['tools']
    return { dotnet: found.dotnet, tools, recording: this.recording ? { pid: this.recording.pid, startedAt: this.recording.startedAt, name: this.recording.name } : null }
  }

  async install(tool: ProfilerToolName): Promise<ProfilerResult> {
    if (!PROFILER_TOOLS.includes(tool)) return { ok: false, error: 'Unknown tool.' }
    const result = await this.backend.install(tool)
    return result.ok ? { ok: true } : { ok: false, error: result.error ?? `Could not install ${tool}.` }
  }

  async processes(): Promise<ProfilerResult<{ processes: ProfilerProcess[] }>> {
    try { return { ok: true, processes: await this.backend.processes() } } catch (error) { return { ok: false, error: message(error) } }
  }

  async countersStart(pid: number): Promise<ProfilerResult> {
    if (!Number.isSafeInteger(pid) || pid <= 4) return { ok: false, error: 'Pick a running .NET process first.' }
    await this.countersStop()
    await this.ensureDir()
    const file = join(this.dir, `counters-${this.now()}.csv`)
    try {
      const tool = await this.backend.startCounters(pid, file)
      const run: CounterRun = { tool, file, offset: 0, seq: 0, samples: [], lease: setTimeout(() => void this.countersStop(), COUNTER_LEASE_MS), exited: false }
      run.lease.unref?.()
      void tool.exited.then((end) => { run.exited = true; if (end.error) run.error = end.error })
      this.counters = run
      return { ok: true }
    } catch (error) {
      return { ok: false, error: message(error) }
    }
  }

  async countersRead(afterSeq: number): Promise<CounterRead> {
    const run = this.counters
    if (!run) return { running: false, samples: [] }
    clearTimeout(run.lease)
    run.lease = setTimeout(() => void this.countersStop(), COUNTER_LEASE_MS)
    run.lease.unref?.()
    await this.tail(run)
    const samples = run.samples.filter((sample) => sample.seq > afterSeq)
    return { running: !run.exited, samples, ...(run.error ? { error: run.error } : {}) }
  }

  /** Reads only the complete lines added since the last read. */
  private async tail(run: CounterRun): Promise<void> {
    let handle
    try { handle = await open(run.file, 'r') } catch { return }
    try {
      const size = (await handle.stat()).size
      if (size <= run.offset) return
      const buffer = Buffer.alloc(Math.min(size - run.offset, 1024 * 1024))
      const { bytesRead } = await handle.read(buffer, 0, buffer.length, run.offset)
      const text = buffer.subarray(0, bytesRead).toString('utf8')
      const end = text.lastIndexOf('\n')
      if (end < 0) return
      run.offset += Buffer.byteLength(text.slice(0, end + 1))
      const fresh = foldSamples(parseCounterCsv(text.slice(0, end)), run.seq + 1)
      run.seq += fresh.length
      run.samples = [...run.samples, ...fresh].slice(-MAX_COUNTER_SAMPLES)
    } finally {
      await handle.close().catch(() => undefined)
    }
  }

  async countersStop(): Promise<void> {
    const run = this.counters
    if (!run) return
    this.counters = null
    clearTimeout(run.lease)
    await run.tool.kill().catch(() => undefined)
    await rm(run.file, { force: true }).catch(() => undefined)
    await rm(`${run.file.replace(/\.csv$/, '')}.csv`, { force: true }).catch(() => undefined)
  }

  async recordStart(pid: number, name: string): Promise<ProfilerResult> {
    if (this.recording) return { ok: false, error: 'A recording is already running.' }
    if (!Number.isSafeInteger(pid) || pid <= 4) return { ok: false, error: 'Pick a running .NET process first.' }
    await this.ensureDir()
    const startedAt = this.now()
    const file = join(this.dir, `trace-${startedAt}-${safe(name)}.speedscope.json`)
    try {
      const tool = await this.backend.startRecord(pid, file)
      const recording: Recording = { tool, file, pid, name, startedAt }
      this.recording = recording
      void tool.exited.then(() => { if (this.recording === recording) this.recording = null })
      return { ok: true }
    } catch (error) {
      return { ok: false, error: message(error) }
    }
  }

  async recordStop(): Promise<OpenTrace> {
    const recording = this.recording
    if (!recording) return { ok: false, error: 'Nothing is recording.' }
    this.recording = null
    const done = await recording.tool.stop()
    if (!done.ok) return { ok: false, error: done.error ?? 'The recording failed.' }
    void this.prune()
    return this.openTrace(`trace-${recording.startedAt}-${safe(recording.name)}`)
  }

  async recordCancel(): Promise<void> {
    const recording = this.recording
    if (!recording) return
    this.recording = null
    await recording.tool.kill().catch(() => undefined)
    await rm(recording.file, { force: true }).catch(() => undefined)
  }

  async traces(): Promise<TraceInfo[]> {
    await this.ensureDir()
    const out: TraceInfo[] = []
    for (const name of await readdir(this.dir).catch(() => [] as string[])) {
      const match = TRACE_FILE.exec(name)
      if (!match) continue
      const info = await stat(join(this.dir, name)).catch(() => null)
      if (info) out.push({ id: name.replace(/\.speedscope\.json$/, ''), label: match[2], at: Number(match[1]), bytes: info.size })
    }
    return out.sort((a, b) => b.at - a.at).slice(0, KEEP_TRACES)
  }

  async openTrace(id: string): Promise<OpenTrace> {
    if (!/^trace-\d+-[\w.-]+$/.test(id)) return { ok: false, error: 'Unknown trace.' }
    const file = join(this.dir, `${id}.speedscope.json`)
    const info = await stat(file).catch(() => null)
    if (!info) return { ok: false, error: 'That trace is no longer on disk.' }
    if (info.size > MAX_TRACE_BYTES) return { ok: false, error: 'That trace is larger than 400 MB, too big to open here.' }
    try {
      const flame = await parseSpeedscope(JSON.parse(await readFile(file, 'utf8')) as SpeedscopeFile)
      const match = TRACE_FILE.exec(`${id}.speedscope.json`)
      return { ok: true, trace: { id, label: match?.[2] ?? id, at: Number(match?.[1] ?? 0), bytes: info.size }, flame: capPayload(flame) }
    } catch (error) {
      return { ok: false, error: `Could not read the trace: ${message(error)}` }
    }
  }

  async heapTake(pid: number, name: string): Promise<ProfilerResult<{ snapshot: HeapInfo }>> {
    if (!Number.isSafeInteger(pid) || pid <= 4) return { ok: false, error: 'Pick a running .NET process first.' }
    await this.ensureDir()
    const at = this.now()
    const id = `heap-${at}-${pid}-${safe(name)}`
    const dump = join(this.dir, `${id}.gcdump`)
    const made = await this.backend.gcdump(pid, dump)
    if (!made.ok) return { ok: false, error: made.error ?? 'dotnet-gcdump could not take a snapshot.' }
    try {
      const text = await this.backend.report(dump)
      await writeFile(join(this.dir, `${id}.report.txt`), text, 'utf8')
      const report = parseGcdumpReport(text)
      this.reports.set(id, report)
      void rm(dump, { force: true })
      void this.prune()
      return { ok: true, snapshot: { id, label: name, at, pid, megabytes: Math.round(report.totalBytes / 1048576 * 10) / 10 } }
    } catch (error) {
      return { ok: false, error: `Could not read the snapshot: ${message(error)}` }
    }
  }

  async heapList(): Promise<HeapInfo[]> {
    await this.ensureDir()
    const out: HeapInfo[] = []
    for (const name of await readdir(this.dir).catch(() => [] as string[])) {
      const match = HEAP_FILE.exec(name)
      if (!match) continue
      const id = name.replace(/\.report\.txt$/, '')
      const report = await this.report(id)
      if (report) out.push({ id, label: match[3], at: Number(match[1]), pid: Number(match[2]), megabytes: Math.round(report.totalBytes / 1048576 * 10) / 10 })
    }
    return out.sort((a, b) => a.at - b.at).slice(-KEEP_HEAPS)
  }

  private async report(id: string): Promise<HeapReport | null> {
    const cached = this.reports.get(id)
    if (cached) return cached
    if (!/^heap-\d+-\d+-[\w.-]+$/.test(id)) return null
    const text = await readFile(join(this.dir, `${id}.report.txt`), 'utf8').catch(() => null)
    if (text === null) return null
    const report = parseGcdumpReport(text)
    this.reports.set(id, report)
    return report
  }

  async heapDiff(before: string, after: string): Promise<ProfilerResult<{ diff: ReturnType<typeof diffHeaps> }>> {
    const [a, b] = await Promise.all([this.report(before), this.report(after)])
    return a && b ? { ok: true, diff: diffHeaps(a, b) } : { ok: false, error: 'One of the snapshots is no longer on disk.' }
  }

  private async prune(): Promise<void> {
    const names = await readdir(this.dir).catch(() => [] as string[])
    const drop = async (pattern: RegExp, keep: number): Promise<void> => {
      const mine = names.filter((name) => pattern.test(name)).sort((a, b) => Number(pattern.exec(b)?.[1]) - Number(pattern.exec(a)?.[1]))
      for (const name of mine.slice(keep)) await rm(join(this.dir, name), { force: true }).catch(() => undefined)
    }
    await drop(TRACE_FILE, KEEP_TRACES)
    await drop(HEAP_FILE, KEEP_HEAPS)
  }

  /** Stops everything still running: used on quit. */
  async closeAll(): Promise<void> {
    await this.countersStop()
    await this.recordCancel()
  }
}

/** One IPC message stays well under 5 MB: the tree is cut down further if its JSON is too big. */
export function capPayload(flame: FlameData, limit = 4 * 1024 * 1024): FlameData {
  let current = flame
  let guard = 0
  while (JSON.stringify(current).length > limit && guard < 8) {
    guard += 1
    const keep = Math.floor(current.rows.length / 2)
    current = shrink(current, keep)
  }
  return current
}

function shrink(flame: FlameData, keep: number): FlameData {
  const sorted = flame.rows.map((row) => row[2]).sort((a, b) => b - a)
  const threshold = sorted[Math.min(keep, sorted.length - 1)] ?? 0
  const map = new Map<number, number>()
  const rows: FlameData['rows'] = []
  flame.rows.forEach((row, index) => {
    if (index !== 0 && (row[2] <= threshold || !map.has(row[4]))) return
    map.set(index, rows.length)
    rows.push([row[0], row[1], row[2], row[3], index === 0 ? -1 : map.get(row[4]) ?? 0])
  })
  return { ...flame, rows, hot: flame.hot.slice(0, Math.max(100, keep)), truncated: true }
}
