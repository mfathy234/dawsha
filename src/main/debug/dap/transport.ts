import { spawn, type ChildProcess } from 'node:child_process'
import { connect, type Socket } from 'node:net'
import type { AdapterSpec } from '../types'
import type { Transport } from './client'

export interface AdapterTransport extends Transport {
  /** The adapter's own stderr and unparsed stdout, last few KB, for failure messages. */
  tail(): string
  /** The adapter's process id, so the application can still end its tree if the debug process is lost. */
  readonly pid?: number
  /** Opens another connection to the same TCP adapter, for js-debug child sessions. */
  sibling(): Promise<AdapterTransport> | null
}

const TAIL_BYTES = 4096
const CONNECT_WINDOW_MS = 15_000
const GRACE_MS = 1500

const KILL_WAIT_MS = 1000

const gone = (child: ChildProcess): boolean => child.exitCode !== null || child.signalCode !== null

/** Kills the adapter and everything it started, and resolves once the process has closed (or after a short wait). */
export function killTree(child: ChildProcess): Promise<void> {
  if (!child.pid || gone(child)) return Promise.resolve()
  return new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, KILL_WAIT_MS)
    timer.unref?.()
    child.once('close', () => { clearTimeout(timer); resolve() })
    if (process.platform === 'win32') {
      const killer = spawn(`${process.env.SystemRoot ?? 'C:\\Windows'}\\System32\\taskkill.exe`, ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true, stdio: 'ignore' })
      killer.once('error', () => child.kill())
    } else {
      try { process.kill(-(child.pid as number), 'SIGKILL') } catch { child.kill('SIGKILL') }
    }
  })
}

/** Gives the adapter a moment to leave on its own, then kills its tree; resolves when it is gone. */
function leave(child: ChildProcess, graceful: () => void): Promise<void> {
  if (gone(child)) return Promise.resolve()
  return new Promise<void>((resolve) => {
    graceful()
    const timer = setTimeout(() => { void killTree(child).then(resolve) }, GRACE_MS)
    timer.unref?.()
    child.once('close', () => { clearTimeout(timer); resolve() })
  })
}

function spawnAdapter(spec: AdapterSpec, onStdout?: (chunk: Buffer) => void): { child: ChildProcess; tail: () => string } {
  const child = spawn(spec.command, spec.args, {
    cwd: spec.cwd,
    env: { ...process.env, ...spec.env },
    windowsHide: true,
    detached: process.platform !== 'win32',
    stdio: ['pipe', 'pipe', 'pipe']
  })
  let tail = ''
  const keep = (chunk: Buffer): void => { tail = (tail + chunk.toString('utf8')).slice(-TAIL_BYTES) }
  child.stderr?.on('data', keep)
  if (onStdout) child.stdout?.on('data', onStdout)
  return { child, tail: () => tail }
}

export function openStdio(spec: AdapterSpec): AdapterTransport {
  const { child, tail } = spawnAdapter(spec)
  const closers: Array<(error?: Error) => void> = []
  let done = false
  const finish = (error?: Error): void => {
    if (done) return
    done = true
    for (const listener of closers) listener(error)
  }
  child.once('error', (error) => finish(new Error(`Could not start the debug adapter: ${error.message}`)))
  child.once('close', () => finish())
  return {
    send: (data) => { child.stdin?.write(data) },
    onData: (listener) => { child.stdout?.on('data', listener) },
    onClose: (listener) => { closers.push(listener) },
    close: () => leave(child, () => { child.stdin?.end() }),
    pid: child.pid,
    tail,
    sibling: () => null
  }
}

function connectOnce(host: string, port: number): Promise<Socket> {
  return new Promise((resolve, reject) => {
    const socket = connect({ host, port })
    socket.once('connect', () => { socket.removeAllListeners('error'); resolve(socket) })
    socket.once('error', reject)
  })
}

async function connectWithin(host: string, port: number, windowMs: number, gone: () => boolean): Promise<Socket> {
  const deadline = Date.now() + windowMs
  for (;;) {
    try { return await connectOnce(host, port) } catch (error) {
      if (gone() || Date.now() > deadline) throw new Error(`Could not connect to the debug adapter on port ${port}: ${(error as Error).message}`)
      await new Promise((resolve) => setTimeout(resolve, 100))
    }
  }
}

function wrapSocket(socket: Socket, child: ChildProcess | null, tail: () => string, again: () => Promise<AdapterTransport>): AdapterTransport {
  return {
    send: (data) => { socket.write(data) },
    onData: (listener) => { socket.on('data', listener) },
    onClose: (listener) => {
      socket.once('close', () => listener())
      socket.once('error', (error) => listener(error))
    },
    close: () => (child ? leave(child, () => { socket.destroy() }) : (socket.destroy(), Promise.resolve())),
    ...(child?.pid ? { pid: child.pid } : {}),
    tail,
    sibling: again
  }
}

/** Starts the adapter (when it has a command) and connects to its port: fixed, or the first group of `portFromOutput` on stdout. */
export async function openTcp(spec: AdapterSpec): Promise<AdapterTransport> {
  const host = spec.host ?? '127.0.0.1'
  let child: ChildProcess | null = null
  let tail = (): string => ''
  let port = spec.port ?? 0
  if (spec.command) {
    let found: (value: number) => void = () => {}
    const announced = new Promise<number>((resolve) => { found = resolve })
    let text = ''
    const pattern = spec.portFromOutput ? new RegExp(spec.portFromOutput) : null
    const spawned = spawnAdapter(spec, (chunk) => {
      if (!pattern || port) return
      text = (text + chunk.toString('utf8')).slice(-TAIL_BYTES)
      const match = pattern.exec(text)
      if (match?.[1]) found(Number(match[1]))
    })
    child = spawned.child
    tail = spawned.tail
    let exited = false
    const early = new Promise<never>((_, reject) => {
      child!.once('close', () => { exited = true; reject(new Error(`The debug adapter stopped before it opened a port. ${tail()}`.trim())) })
      child!.once('error', (error) => reject(new Error(`Could not start the debug adapter: ${error.message}`)))
    })
    early.catch(() => {})
    try {
      if (pattern && !port) port = await Promise.race([announced, early, new Promise<never>((_, reject) => setTimeout(() => reject(new Error('The debug adapter did not report its port.')), CONNECT_WINDOW_MS).unref?.())])
      const socket = await Promise.race([connectWithin(host, port, CONNECT_WINDOW_MS, () => exited), early])
      return wrapSocket(socket, child, tail, () => openTcp({ ...spec, command: '', args: [], port }).then((next) => next))
    } catch (error) {
      await killTree(child)
      throw error
    }
  }
  const socket = await connectWithin(host, port, CONNECT_WINDOW_MS, () => false)
  return wrapSocket(socket, null, tail, () => openTcp({ ...spec, command: '', args: [], port }))
}

export function openAdapter(spec: AdapterSpec): Promise<AdapterTransport> {
  return spec.transport === 'tcp' ? openTcp(spec) : Promise.resolve(openStdio(spec))
}
