import { execFile, spawn, type ChildProcess } from 'node:child_process'
import { access, appendFile, copyFile, readFile, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { PROFILER_TOOLS, type ProfilerProcess, type ProfilerToolName } from '../../shared/profilerIpc'
import { processTable } from '../processSampler'
import { devPorts } from '../devPortsService'
import { isDotNetCommand } from '../liveRequests'

const exec = promisify(execFile)
const windows = process.platform === 'win32'

export interface ProfilerDetect {
  dotnet: boolean
  tools: Record<ProfilerToolName, boolean>
}

export interface RunningTool {
  /** Asks the tool to finish and write its file; resolves once it has exited. */
  stop(): Promise<{ ok: boolean; error?: string }>
  /** Ends it without caring for the file. */
  kill(): Promise<void>
  /** Resolves when the tool exits by itself. */
  exited: Promise<{ code: number | null; error?: string }>
}

/** Everything the profiler asks of the machine. A real one runs the .NET tools; a stub answers from fixture files. */
export interface ProfilerBackend {
  detect(): Promise<ProfilerDetect>
  install(tool: ProfilerToolName): Promise<{ ok: boolean; error?: string }>
  processes(): Promise<ProfilerProcess[]>
  startCounters(pid: number, file: string): Promise<RunningTool>
  startRecord(pid: number, file: string): Promise<RunningTool>
  gcdump(pid: number, file: string): Promise<{ ok: boolean; error?: string }>
  report(file: string): Promise<string>
}

const taskkill = (pid: number): Promise<void> => new Promise((resolve) => {
  execFile('taskkill', ['/PID', String(pid), '/T', '/F'], { windowsHide: true, timeout: 3000 }, () => resolve())
})

async function killTree(child: ChildProcess): Promise<void> {
  if (child.pid === undefined || child.exitCode !== null) return
  if (windows) await taskkill(child.pid)
  else child.kill('SIGTERM')
}

async function exists(path: string): Promise<boolean> {
  try { await access(path); return true } catch { return false }
}

export async function toolFile(name: string): Promise<string> {
  const local = join(homedir(), '.dotnet', 'tools', windows ? `${name}.exe` : name)
  return (await exists(local)) ? local : name
}

async function runs(file: string, args: string[], timeout = 8000): Promise<boolean> {
  try { await exec(file, args, { windowsHide: true, timeout }); return true } catch { return false }
}

function launch(file: string, args: string[]): RunningTool {
  const child = spawn(file, args, { windowsHide: true, stdio: ['pipe', 'pipe', 'pipe'] })
  let output = ''
  const take = (chunk: Buffer): void => { output = (output + chunk.toString()).slice(-4000) }
  child.stdout.on('data', take)
  child.stderr.on('data', take)
  const exited = new Promise<{ code: number | null; error?: string }>((resolve) => {
    child.on('error', (error) => resolve({ code: null, error: error.message }))
    child.on('close', (code) => resolve({ code, ...(code === 0 ? {} : { error: output.trim().split(/\r?\n/).slice(-3).join(' ') || `exited with code ${code}` }) }))
  })
  return {
    exited,
    async stop() {
      // dotnet-trace finishes the file when it reads a line on stdin; counters write as they go and stop on a kill.
      try { child.stdin.write('\n') } catch { /* already gone */ }
      const timer = new Promise<'late'>((resolve) => setTimeout(() => resolve('late'), 15000).unref())
      const winner = await Promise.race([exited, timer])
      if (winner === 'late') {
        await killTree(child)
        return { ok: false, error: 'The tool did not finish in time.' }
      }
      return winner.error && winner.code !== 0 ? { ok: false, error: winner.error } : { ok: true }
    },
    async kill() { await killTree(child) }
  }
}

const DOTNET_NAME = /^dotnet(\.exe)?$/i
const BUILT_APP = /[\\/]bin[\\/](?:Debug|Release)[\\/]net\d+\.\d+/i

export const realBackend: ProfilerBackend = {
  async detect() {
    const dotnet = await runs('dotnet', ['--version'])
    const tools = { 'dotnet-trace': false, 'dotnet-counters': false, 'dotnet-gcdump': false }
    await Promise.all(PROFILER_TOOLS.map(async (name) => { tools[name] = dotnet && await runs(await toolFile(name), ['--version']) }))
    return { dotnet, tools }
  },
  async install(tool) {
    try {
      await exec('dotnet', ['tool', 'install', '-g', tool], { windowsHide: true, timeout: 180000 })
      return { ok: true }
    } catch (error) {
      const text = String((error as { stderr?: string; stdout?: string }).stderr || (error as { stdout?: string }).stdout || (error as Error).message)
      if (/already installed/i.test(text)) return { ok: true }
      return { ok: false, error: text.trim().split(/\r?\n/).slice(0, 3).join(' ') }
    }
  },
  async processes() {
    const [table, ports] = await Promise.all([processTable.get(), devPorts.read()])
    const byPid = new Map<number, { run?: string; port?: number }>()
    if (ports.ok) for (const port of ports.ports) if (!byPid.has(port.pid)) byPid.set(port.pid, { run: port.run?.name, port: port.port })
    const out: ProfilerProcess[] = []
    for (const row of table.rows) {
      const extra = byPid.get(row.pid)
      if (!DOTNET_NAME.test(row.name) && !isDotNetCommand(row.command) && !BUILT_APP.test(row.command) && !extra?.run) continue
      if (row.pid === process.pid) continue
      out.push({ pid: row.pid, name: row.name.replace(/\.exe$/i, ''), command: row.command, ...(extra?.run ? { run: extra.run } : {}), ...(extra?.port ? { port: extra.port } : {}) })
    }
    return out.sort((a, b) => Number(!!b.run) - Number(!!a.run) || a.name.localeCompare(b.name)).slice(0, 100)
  },
  async startCounters(pid, file) {
    return launch(await toolFile('dotnet-counters'), ['collect', '--process-id', String(pid), '--format', 'csv', '--output', file.replace(/\.csv$/, ''), '--refresh-interval', '1', '--counters', 'System.Runtime'])
  },
  async startRecord(pid, file) {
    return launch(await toolFile('dotnet-trace'), ['collect', '--process-id', String(pid), '--format', 'speedscope', '--output', file.replace(/\.speedscope\.json$/, ''), '--profile', 'cpu-sampling'])
  },
  async gcdump(pid, file) {
    try {
      await exec(await toolFile('dotnet-gcdump'), ['collect', '--process-id', String(pid), '--output', file], { windowsHide: true, timeout: 120000 })
      return { ok: true }
    } catch (error) {
      return { ok: false, error: String((error as { stderr?: string; stdout?: string }).stdout || (error as Error).message).trim().split(/\r?\n/).slice(0, 3).join(' ') }
    }
  },
  async report(file) {
    const { stdout } = await exec(await toolFile('dotnet-gcdump'), ['report', file], { windowsHide: true, timeout: 60000, maxBuffer: 16 * 1024 * 1024 })
    return stdout
  }
}

const never = (): Promise<{ code: number | null }> => new Promise(() => undefined)

/** For tests: answers from the files in the folder named by DAWSHA_PROFILER_STUB instead of running the .NET tools. */
export function stubBackend(dir: string): ProfilerBackend {
  const missingFile = join(dir, 'missing.txt')
  const read = (name: string): Promise<string> => readFile(join(dir, name), 'utf8')
  let dumps = 0
  return {
    async detect() {
      const missing = (await read('missing.txt').catch(() => '')).split(/\s+/).filter(Boolean)
      return { dotnet: true, tools: { 'dotnet-trace': !missing.includes('dotnet-trace'), 'dotnet-counters': !missing.includes('dotnet-counters'), 'dotnet-gcdump': !missing.includes('dotnet-gcdump') } }
    },
    async install(tool) {
      await appendFile(join(dir, 'installs.log'), `dotnet tool install -g ${tool}\n`)
      const missing = (await read('missing.txt').catch(() => '')).split(/\s+/).filter((name) => name && name !== tool)
      await writeFile(missingFile, missing.join('\n'))
      return { ok: true }
    },
    async processes() {
      return JSON.parse(await read('processes.json').catch(() => '[]')) as ProfilerProcess[]
    },
    async startCounters(_pid, file) {
      await appendFile(join(dir, 'spawned.log'), 'counters\n').catch(() => undefined)
      const lines = (await read('counters.csv')).split(/\r?\n/).filter(Boolean)
      await writeFile(file, `${lines[0]}\n`)
      let index = 1
      let timer: NodeJS.Timeout | undefined
      let stopped = false
      const step = async (): Promise<void> => {
        if (stopped || index >= lines.length) return
        await appendFile(file, `${lines.slice(index, index + 6).join('\n')}\n`)
        index += 6
        timer = setTimeout(() => void step(), 250)
      }
      await step()
      const stop = async (): Promise<{ ok: boolean }> => { stopped = true; clearTimeout(timer); return { ok: true } }
      return { exited: never(), stop, kill: async () => void (await stop()) }
    },
    async startRecord(_pid, file) {
      await appendFile(join(dir, 'spawned.log'), 'record\n').catch(() => undefined)
      let done = false
      return {
        exited: never(),
        async stop() { if (!done) { done = true; await copyFile(join(dir, 'trace.speedscope.json'), file) } return { ok: true } },
        async kill() { done = true }
      }
    },
    async gcdump(_pid, file) {
      dumps += 1
      await writeFile(file, `stub gcdump ${dumps}`)
      return { ok: true }
    },
    async report(file) {
      const number = /(\d+)/.exec(await readFile(file, 'utf8'))?.[1] ?? '1'
      return read(`gcdump-${number}.txt`)
    }
  }
}

export const defaultBackend = (): ProfilerBackend => (process.env.DAWSHA_PROFILER_STUB ? stubBackend(process.env.DAWSHA_PROFILER_STUB) : realBackend)
