import { QUERY_TIMEOUT_MS } from '../../shared/dbConnections'
import type { HostReply, HostRequest } from './protocol'

export const HOST_IDLE_MS = 5 * 60_000
const GRACE_MS = 3000

export interface HostProcess {
  postMessage(message: unknown): void
  onMessage(listener: (message: HostReply) => void): void
  onExit(listener: () => void): void
  kill(): void
}

type Without<T> = T extends unknown ? Omit<T, 'id'> : never

interface Pending { resolve(reply: HostReply): void; timer: ReturnType<typeof setTimeout> }

/**
 * Main's side of the database utility process. The process is forked on the first request, killed after five idle minutes
 * and on quit, and killed when a request outlives its time limit: that also stops a synchronous SQLite statement.
 */
export function createHostClient(fork: () => HostProcess, idleMs = HOST_IDLE_MS, requestMs = QUERY_TIMEOUT_MS + GRACE_MS) {
  let child: HostProcess | undefined
  let nextId = 1
  let idle: ReturnType<typeof setTimeout> | undefined
  const pending = new Map<number, Pending>()

  function failAll(error: string): void {
    for (const [id, entry] of pending) {
      clearTimeout(entry.timer)
      entry.resolve({ id, ok: false, error })
    }
    pending.clear()
  }

  function stop(error = 'The database process was stopped.'): void {
    clearTimeout(idle)
    const gone = child
    child = undefined
    failAll(error)
    gone?.kill()
  }

  function ensure(): HostProcess {
    if (child) return child
    const started = fork()
    child = started
    started.onMessage((reply) => {
      const entry = pending.get(reply.id)
      if (!entry) return
      pending.delete(reply.id)
      clearTimeout(entry.timer)
      entry.resolve(reply)
      if (!pending.size) armIdle()
    })
    started.onExit(() => { if (child === started) { child = undefined; failAll('The database process stopped unexpectedly. Try again.') } })
    return started
  }

  function armIdle(): void {
    clearTimeout(idle)
    idle = setTimeout(() => stop(), idleMs)
    idle.unref?.()
  }

  return {
    call(request: Without<HostRequest>): Promise<HostReply> {
      clearTimeout(idle)
      const id = nextId++
      return new Promise<HostReply>((resolve) => {
        const timer = setTimeout(() => stop('The query took longer than 30 seconds and was stopped.'), requestMs)
        pending.set(id, { resolve, timer })
        try { ensure().postMessage({ ...request, id }) } catch {
          pending.delete(id)
          clearTimeout(timer)
          resolve({ id, ok: false, error: 'The database process could not be started.' })
        }
      })
    },
    /** Cancels whatever is running by stopping the process; saved connections reopen on the next call. */
    cancel(): void { if (pending.size) stop('The query was cancelled.') },
    dispose(): void { stop() },
    get running(): boolean { return !!child }
  }
}
