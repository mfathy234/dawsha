import type { DebugEvent, SessionSnapshot } from '../../shared/debug'
import { HOST_OPS, type HostMessage, type HostReply, type HostRequest } from './protocol'

export const DEBUG_HOST_IDLE_MS = 60_000
export const START_TIMEOUT_MS = 150_000
export const CALL_TIMEOUT_MS = 30_000

export interface HostProcess {
  postMessage(message: unknown): void
  onMessage(listener: (message: HostMessage) => void): void
  onExit(listener: () => void): void
  kill(): void
}

type Without<T> = T extends unknown ? Omit<T, 'id'> : never

interface Pending { resolve(reply: HostReply): void; timer: ReturnType<typeof setTimeout> }

const isReply = (message: unknown): message is HostReply => !!message && typeof message === 'object' && typeof (message as HostReply).id === 'number' && typeof (message as HostReply).ok === 'boolean'
const isAdapter = (message: unknown): message is { adapter: true; pid: number; gone?: true } => !!message && typeof message === 'object' && (message as { adapter?: unknown }).adapter === true && Number.isInteger((message as { pid?: unknown }).pid)
const isPush = (message: unknown): message is { push: true; event: DebugEvent } => !!message && typeof message === 'object' && (message as { push?: unknown }).push === true && typeof (message as { event?: { type?: unknown } }).event?.type === 'string'

/**
 * Main's side of the debug utility process. It is forked on the first request, killed a minute after the last session ends
 * and on quit; main validates what crosses and forwards it. Sessions the process takes with it are reported as ended.
 */
export function createHostClient(fork: () => HostProcess, idleMs = DEBUG_HOST_IDLE_MS) {
  let child: HostProcess | undefined
  let nextId = 1
  let idle: ReturnType<typeof setTimeout> | undefined
  const pending = new Map<number, Pending>()
  const live = new Map<string, SessionSnapshot>()
  const listeners = new Set<(event: DebugEvent) => void>()
  const exits = new Set<() => void>()
  const adapters = new Set<number>()

  const publish = (event: DebugEvent): void => { for (const listener of [...listeners]) listener(event) }

  function armIdle(): void {
    clearTimeout(idle)
    idle = undefined
    if (!child || live.size || pending.size) return
    idle = setTimeout(() => stop(), idleMs)
    idle.unref?.()
  }

  function failAll(error: string): void {
    for (const [id, entry] of pending) {
      clearTimeout(entry.timer)
      entry.resolve({ id, ok: false, error })
    }
    pending.clear()
  }

  function lose(): void {
    failAll('The debug process stopped unexpectedly.')
    const lost = [...live.values()]
    live.clear()
    for (const session of lost) publish({ type: 'session', session: { ...session, state: 'ended', top: null } })
    for (const listener of exits) listener()
  }

  function stop(): void {
    clearTimeout(idle)
    const gone = child
    child = undefined
    if (!gone) return
    gone.kill()
    lose()
  }

  function onMessage(message: unknown): void {
    if (isReply(message)) {
      const entry = pending.get(message.id)
      if (!entry) return
      pending.delete(message.id)
      clearTimeout(entry.timer)
      entry.resolve(message)
      armIdle()
    } else if (isAdapter(message)) {
      if (message.gone) adapters.delete(message.pid)
      else adapters.add(message.pid)
    } else if (isPush(message)) {
      if (message.event.type === 'session') {
        const { session } = message.event
        if (session.state === 'ended') live.delete(session.id)
        else live.set(session.id, session)
      }
      publish(message.event)
      armIdle()
    }
  }

  function ensure(): HostProcess {
    if (child) return child
    const started = fork()
    child = started
    started.onMessage(onMessage)
    started.onExit(() => { if (child === started) { child = undefined; clearTimeout(idle); lose() } })
    return started
  }

  return {
    call(request: Without<HostRequest>): Promise<HostReply> {
      clearTimeout(idle)
      const id = nextId++
      if (!HOST_OPS.includes(request.op)) return Promise.resolve({ id, ok: false, error: 'Unknown debug request.' })
      return new Promise<HostReply>((resolve) => {
        const timer = setTimeout(() => {
          pending.delete(id)
          resolve({ id, ok: false, error: `The debugger did not answer ${request.op}.` })
          armIdle()
        }, request.op === 'start' ? START_TIMEOUT_MS : CALL_TIMEOUT_MS)
        timer.unref?.()
        pending.set(id, { resolve, timer })
        try { ensure().postMessage({ ...request, id }) } catch {
          pending.delete(id)
          clearTimeout(timer)
          resolve({ id, ok: false, error: 'The debug process could not be started.' })
        }
      })
    },
    onEvent(listener: (event: DebugEvent) => void): () => void {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    },
    onExit(listener: () => void): () => void {
      exits.add(listener)
      return () => { exits.delete(listener) }
    },
    /** Adapter processes the debug process started and has not reported closed. */
    adapterPids(): number[] { return [...adapters] },
    liveSessions(): SessionSnapshot[] { return [...live.values()] },
    dispose(): void { stop() },
    get running(): boolean { return !!child }
  }
}
