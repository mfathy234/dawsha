/** Parsers and maths for the shared process sampler. Pure, so main and the tests share them. */

export interface TableRow {
  pid: number
  ppid: number
  name: string
  command: string
  startedAt: number | null
  memoryBytes: number
  /** Total processor time used so far, in milliseconds; null when the platform did not say. */
  cpuMs: number | null
}

export interface LiveProcess { pid: number; memoryMB: number; cpu: number | null }
export interface LiveContainer { id: string; memoryMB: number; cpu: number | null }
export interface LiveSnapshot { at: number; processes: LiveProcess[]; containers: LiveContainer[] }

export const MAX_TABLE_ROWS = 4096
export const MAX_WATCHED_PIDS = 32
const MAX_COMMAND = 300

/** The Windows script prints one object per process: `{ pid, ppid, name, cmd, started, mem, cpu }` with cpu in milliseconds. */
export function parseWindowsTable(json: string): TableRow[] {
  let raw: unknown
  try { raw = JSON.parse(json) } catch { return [] }
  const rows: TableRow[] = []
  for (const item of Array.isArray(raw) ? raw : [raw]) {
    if (!item || typeof item !== 'object') continue
    const v = item as Record<string, unknown>
    if (!Number.isInteger(v.pid) || (v.pid as number) <= 0 || !Number.isInteger(v.ppid)) continue
    const num = (x: unknown) => (typeof x === 'number' && Number.isFinite(x) && x >= 0 ? x : null)
    rows.push({
      pid: v.pid as number, ppid: v.ppid as number,
      name: typeof v.name === 'string' ? v.name.slice(0, 120) : '',
      command: typeof v.cmd === 'string' ? v.cmd.slice(0, MAX_COMMAND) : '',
      startedAt: num(v.started) || null, memoryBytes: num(v.mem) ?? 0, cpuMs: num(v.cpu)
    })
    if (rows.length >= MAX_TABLE_ROWS) break
  }
  return rows
}

/** `ps` CPU time: `[[dd-]hh:]mm:ss`, with fractions on macOS. */
export function cpuTimeMs(text: string): number | null {
  const match = /^(?:(\d+)-)?(?:(\d+):)?(\d+):(\d+(?:\.\d+)?)$/.exec(text)
  if (!match) return null
  return (((Number(match[1] ?? 0) * 24 + Number(match[2] ?? 0)) * 60 + Number(match[3])) * 60 + Number(match[4])) * 1000
}

/** `ps -axo pid=,ppid=,lstart=,rss=,time=,command=` */
export function parsePosixTable(text: string): TableRow[] {
  const rows: TableRow[] = []
  for (const line of text.split(/\r?\n/)) {
    const m = /^\s*(\d+)\s+(\d+)\s+(\w{3}\s+\w{3}\s+\d{1,2}\s+\d{2}:\d{2}:\d{2}\s+\d{4})\s+(\d+)\s+(\S+)\s+(.*)$/.exec(line)
    if (!m) continue
    const started = Date.parse(m[3])
    const command = m[6].trim().slice(0, MAX_COMMAND)
    const first = command.split(/\s+/)[0] ?? ''
    rows.push({
      pid: Number(m[1]), ppid: Number(m[2]), name: first.split('/').pop() ?? '', command,
      startedAt: Number.isFinite(started) ? started : null, memoryBytes: Number(m[4]) * 1024, cpuMs: cpuTimeMs(m[5])
    })
    if (rows.length >= MAX_TABLE_ROWS) break
  }
  return rows
}

/** Percent of one core used between two readings of a process's total processor time. */
export function cpuPercent(previous: { cpuMs: number; at: number } | undefined, cpuMs: number | null, at: number): number | null {
  if (!previous || cpuMs === null || at <= previous.at || cpuMs < previous.cpuMs) return null
  return Math.round(((cpuMs - previous.cpuMs) / (at - previous.at)) * 1000) / 10
}

/** One tick from the Windows sampler child: lines of `pid workingSetKB cpuMs`, ended by `--`. */
export function parseLiveLine(line: string): { pid: number; memoryKB: number; cpuMs: number } | null {
  const m = /^(\d+) (\d+) (\d+)$/.exec(line.trim())
  return m ? { pid: Number(m[1]), memoryKB: Number(m[2]), cpuMs: Number(m[3]) } : null
}

/** `ps -o pid=,rss=,pcpu=` rows for the watched pids. */
export function parsePosixLive(text: string): LiveProcess[] {
  return text.split(/\r?\n/).flatMap((line) => {
    const [pid, rss, cpu] = line.trim().split(/\s+/).map(Number)
    if (!Number.isSafeInteger(pid) || pid <= 0 || !Number.isFinite(rss) || rss < 0) return []
    return [{ pid, memoryMB: Math.round(rss / 1024), cpu: Number.isFinite(cpu) && cpu >= 0 ? cpu : null }]
  })
}

const UNITS: Record<string, number> = { b: 1 / 1048576, kb: 1 / 1024, kib: 1 / 1024, mb: 1, mib: 1, gb: 1024, gib: 1024, tb: 1048576, tib: 1048576 }

/** `docker stats --format "{{.ID}}\t{{.CPUPerc}}\t{{.MemUsage}}"` */
export function parseDockerStats(text: string): LiveContainer[] {
  const out: LiveContainer[] = []
  for (const line of text.split(/\r?\n/)) {
    const [id, cpu = '', usage = ''] = line.replace(/\x1b\[[0-9;]*[A-Za-z]/g, '').split('\t')
    if (!/^[a-f0-9]{12,64}$/.test(id ?? '')) continue
    const mem = /^([\d.]+)\s*([A-Za-z]+)/.exec(usage)
    const percent = /^([\d.]+)%$/.exec(cpu.trim())
    out.push({
      id, cpu: percent ? Number(percent[1]) : null,
      memoryMB: mem && UNITS[mem[2].toLowerCase()] !== undefined ? Math.round(Number(mem[1]) * UNITS[mem[2].toLowerCase()]) : 0
    })
  }
  return out
}
