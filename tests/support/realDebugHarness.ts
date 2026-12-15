import { execFile } from 'node:child_process'
import { mkdir, realpath, writeFile, mkdtemp } from 'node:fs/promises'
import { homedir, tmpdir } from 'node:os'
import { join } from 'node:path'
import { createServer } from 'node:net'
import { expect, vi } from 'vitest'
import type { DebugEvent, RunApp, SessionSnapshot } from '../../src/shared/debug'
import { BreakpointStore } from '../../src/main/debug/breakpointStore'
import { createHost } from '../../src/main/debug/host'
import type { HostProcess } from '../../src/main/debug/hostClient'
import type { HostMessage } from '../../src/main/debug/protocol'
import { createRunService } from '../../src/main/debug/runService'
import { createDebugSessions } from '../../src/main/debug/sessions'
import { createToolchain } from '../../src/main/toolchain'

export const enabled = process.env.DAWSHA_REAL_DEBUG === '1'

export function run(file: string, args: string[], cwd: string, timeout = 240_000): Promise<string> {
  return new Promise((resolve, reject) => {
    execFile(file, args, { cwd, windowsHide: true, timeout, maxBuffer: 16 << 20, shell: process.platform === 'win32' && /\.(cmd|bat)$/i.test(file) }, (error, stdout, stderr) => (error ? reject(new Error(`${file} ${args.join(' ')}: ${stdout}${stderr}`)) : resolve(String(stdout))))
  })
}

export function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const address = server.address()
      server.close(() => (address && typeof address === 'object' ? resolve(address.port) : reject(new Error('No port'))))
    })
  })
}

function inProcessFork(): HostProcess {
  let listener: (message: HostMessage) => void = () => {}
  const host = createHost((message) => queueMicrotask(() => listener(message)))
  return {
    postMessage: (message) => { void host.handle(message as never).then((reply) => listener(reply)) },
    onMessage: (l) => { listener = l },
    onExit: () => {},
    kill: () => {}
  }
}

export async function tempProject(prefix: string): Promise<string> {
  return realpath(await mkdtemp(join(tmpdir(), `dawsha-real-${prefix}-`)))
}

export async function write(root: string, rel: string, text: string): Promise<void> {
  const file = join(root, rel)
  await mkdir(join(file, '..'), { recursive: true })
  await writeFile(file, text)
}

export function harness(dotnetDebugger?: 'netcoredbg') {
  const toolchainDir = process.env.DAWSHA_TOOLCHAIN_DIR || join(homedir(), '.dawsha-real-debug-toolchain')
  const events: DebugEvent[] = []
  const toolchain = createToolchain({ dir: toolchainDir, emit: (event) => events.push(event), ...(dotnetDebugger ? { dotnetRuntimes: async () => [] } : {}) })
  const store = new BreakpointStore(join(toolchainDir, `bp-${Date.now()}.json`), 20)
  const sessions = createDebugSessions({ fork: inProcessFork, store })
  const runs = createRunService({
    emit: (event) => events.push(event),
    toolchain,
    sessions: async () => sessions,
    breakpoints: (folder) => sessions.saved(folder),
    ports: { owner: async () => null, stop: async () => true }
  })
  sessions.onEvent((event) => { runs.onSessionEvent(event); if (event.type !== 'output') events.push(event) })

  const waitFor = async <T extends DebugEvent>(predicate: (event: DebugEvent) => event is T, timeout = 90_000): Promise<T> => {
    await vi.waitFor(() => expect(events.some(predicate)).toBe(true), { timeout, interval: 100 })
    return events.filter(predicate).at(-1)!
  }
  const pausedCount = (): number => events.filter((event) => event.type === 'session' && event.session.state === 'paused').length
  const nextPause = async (before: number, timeout = 90_000): Promise<SessionSnapshot> => {
    await vi.waitFor(() => expect(pausedCount()).toBeGreaterThan(before), { timeout, interval: 100 })
    return (events.filter((event) => event.type === 'session' && event.session.state === 'paused').at(-1) as { session: SessionSnapshot }).session
  }
  const outputOf = (app: RunApp): string => runs.output(app.id).text
  async function install(id: 'sharpdbg' | 'netcoredbg' | 'js-debug' | 'debugpy'): Promise<void> {
    if (!(await toolchain.status(id)).installed) await toolchain.install(id)
  }
  return { events, toolchain, sessions, runs, waitFor, nextPause, pausedCount, outputOf, install, async dispose() { await runs.dispose(); await sessions.dispose() } }
}
