import type { HostEvent, HostMessage, HostReply, HostRequest } from './protocol'
import { isHostEvent } from './protocol'

export const HOST_QUIET_MS = 60_000
/** Longer than the host needs: a server gets 1 s to answer shutdown and 3 s to be killed. */
export const SHUTDOWN_MS = 5000

export interface HostProcess {
  postMessage(message: unknown): void
  onMessage(listener: (message: HostMessage) => void): void
  onExit(listener: () => void): void
  kill(): void
}

type Without<T> = T extends unknown ? Omit<T, 'id'> : never
export type HostCall = Without<HostRequest>

/**
 * Main's side of the language utility process. The process is forked on the first call, killed a minute after the host
 * reports that no document and no server is left, and killed on quit. Replies are matched by id; events go to a listener.
 */
export function createLspHostClient(fork: () => HostProcess, quietMs = HOST_QUIET_MS) {
  let child: HostProcess | undefined
  let nextId = 1
  let quiet: ReturnType<typeof setTimeout> | undefined
  const pending = new Map<number, (reply: HostReply) => void>()
  const listeners = new Set<(event: HostEvent) => void>()
  const processes = new Set<number>()

  function failAll(error: string): void {
    for (const [id, resolve] of pending) resolve({ id, ok: false, error })
    pending.clear()
  }

  function stop(error = 'The language process was stopped.'): void {
    clearTimeout(quiet)
    const gone = child
    child = undefined
    failAll(error)
    gone?.kill()
  }

  function ensure(): HostProcess {
    if (child) return child
    const started = fork()
    child = started
    started.onMessage((message) => {
      if (isHostEvent(message)) {
        if (message.event === 'process') {
          if (message.gone) processes.delete(message.pid)
          else processes.add(message.pid)
          return
        }
        if (message.event === 'quiet') {
          clearTimeout(quiet)
          quiet = setTimeout(() => { if (child === started) stop() }, quietMs)
          quiet.unref?.()
        }
        for (const listener of listeners) listener(message)
        return
      }
      const resolve = pending.get(message.id)
      if (!resolve) return
      pending.delete(message.id)
      resolve(message)
    })
    started.onExit(() => {
      if (child !== started) return
      child = undefined
      failAll('The language process stopped unexpectedly.')
      for (const listener of listeners) listener({ event: 'state', key: '*', state: 'stopped', message: 'The language process stopped unexpectedly.' })
    })
    return started
  }

  return {
    call(request: HostCall): Promise<HostReply> {
      clearTimeout(quiet)
      const id = nextId++
      return new Promise<HostReply>((resolve) => {
        pending.set(id, resolve)
        try { ensure().postMessage({ ...request, id }) } catch {
          pending.delete(id)
          resolve({ id, ok: false, error: 'The language process could not be started.' })
        }
      })
    },
    /** Sends a request and returns its id at once, so the caller can cancel it before it is answered. */
    start(request: HostCall): { id: number; reply: Promise<HostReply> } {
      clearTimeout(quiet)
      const id = nextId++
      const reply = new Promise<HostReply>((resolve) => {
        pending.set(id, resolve)
        try { ensure().postMessage({ ...request, id }) } catch {
          pending.delete(id)
          resolve({ id, ok: false, error: 'The language process could not be started.' })
        }
      })
      return { id, reply }
    },
    /** Fire and forget; the reply is dropped. */
    post(request: HostCall): void { void this.call(request) },
    onEvent(listener: (event: HostEvent) => void): () => void {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    },
    dispose(): void { stop() },
    /** Asks the language process to stop its servers, waits up to `ms`, then kills it. */
    async shutdown(ms = SHUTDOWN_MS): Promise<void> {
      if (!child) return
      let timer: ReturnType<typeof setTimeout> | undefined
      try {
        await Promise.race([this.call({ op: 'shutdown' }), new Promise<void>((resolve) => { timer = setTimeout(resolve, ms) })])
      } finally {
        clearTimeout(timer)
        stop('The language process was shut down.')
      }
    },
    /** Server processes the language process started and has not reported closed. */
    serverPids(): number[] { return [...processes] },
    get running(): boolean { return !!child }
  }
}

export type LspHostClient = ReturnType<typeof createLspHostClient>
export type HostClient = Pick<LspHostClient, 'call' | 'start' | 'post' | 'onEvent' | 'dispose'> & Partial<Pick<LspHostClient, 'shutdown' | 'serverPids'>>
