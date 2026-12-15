import { copyFile, mkdir, open, readdir, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { parseCounterJson, foldSamples, type CounterSample } from '../../shared/dotnetCounters'
import { diffHeaps, parseGcdumpReport, type HeapReport } from '../../shared/gcdumpReport'
import { FRAME_KIND_LABEL, type FlameData } from '../../shared/speedscope'
import { parseTraceFile, type TraceParser } from './parseFile'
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

  constructor(private readonly backend: ProfilerBackend, private readonly dir: string, private readonly now: () => number = Date.now, private readonly parser: TraceParser = parseTraceFile) {}

  private lastOpened: { id: string; flame: FlameData } | null = null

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
    const file = join(this.dir, `counters-${this.now()}.json`)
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

  /** Reads only the complete events added since the last read. */
  private async tail(run: CounterRun): Promise<void> {
    let handle
    try { handle = await open(run.file, 'r') } catch { return }
    try {
      const size = (await handle.stat()).size
      if (size <= run.offset) return
      const buffer = Buffer.alloc(Math.min(size - run.offset, 1024 * 1024))
      const { bytesRead } = await handle.read(buffer, 0, buffer.length, run.offset)
      const text = buffer.subarray(0, bytesRead).toString('utf8')
      const { rows, consumed } = parseCounterJson(text)
      if (consumed === 0) return
      run.offset += Buffer.byteLength(text.slice(0, consumed))
      const fresh = foldSamples(rows, run.seq + 1)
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
      if (!info) continue
      const id = name.replace(/\.speedscope\.json$/, '')
      const meta = await readFile(join(this.dir, `${id}.meta.json`), 'utf8').then((text) => JSON.parse(text) as { durationMs?: number; samples?: number }, () => ({}) as { durationMs?: number; samples?: number })
      out.push({ id, label: match[2], at: Number(match[1]), bytes: info.size, ...(typeof meta.durationMs === 'number' ? { durationMs: meta.durationMs } : {}), ...(typeof meta.samples === 'number' ? { samples: meta.samples } : {}) })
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
      const flame = await this.parser(file)
      this.lastOpened = { id, flame }
      const match = TRACE_FILE.exec(`${id}.speedscope.json`)
      void writeFile(join(this.dir, `${id}.meta.json`), JSON.stringify({ durationMs: flame.totalMs, samples: flame.samples }), 'utf8').catch(() => undefined)
      return { ok: true, trace: { id, label: match?.[2] ?? id, at: Number(match?.[1] ?? 0), bytes: info.size, durationMs: flame.totalMs, samples: flame.samples }, flame }
    } catch (error) {
      return { ok: false, error: `Could not read the trace: ${message(error)}` }
    }
  }

  /** Copies the trace's speedscope file, or writes its hot-spot table as csv, to a path the person chose. */
  async exportTo(id: string, what: 'trace' | 'hot', target: string): Promise<ProfilerResult> {
    if (!/^trace-\d+-[\w.-]+$/.test(id)) return { ok: false, error: 'Unknown trace.' }
    const file = join(this.dir, `${id}.speedscope.json`)
    try {
      if (what === 'trace') {
        await copyFile(file, target)
        return { ok: true }
      }
      const flame = this.lastOpened?.id === id ? this.lastOpened.flame : await this.parser(file)
      const quote = (text: string): string => `"${text.replace(/"/g, '""')}"`
      const lines = ['Method,Self ms,Total ms,Kind', ...flame.hot.map((spot) => `${quote(spot.name)},${spot.self},${spot.total},${FRAME_KIND_LABEL[spot.kind]}`)]
      await writeFile(target, `${lines.join('\n')}\n`, 'utf8')
      return { ok: true }
    } catch (error) {
      return { ok: false, error: `Could not export: ${message(error)}` }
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
      for (const name of mine.slice(keep)) {
        await rm(join(this.dir, name), { force: true }).catch(() => undefined)
        await rm(join(this.dir, name.replace(/\.speedscope\.json$/, '.meta.json')), { force: true }).catch(() => undefined)
      }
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

export { capPayload } from './parseFile'
