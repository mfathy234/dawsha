import { spawn, type ChildProcess } from 'node:child_process'
import { createInterface } from 'node:readline'
import { dockerCwd, dockerEnv, dockerExecutable, dockerHost } from './dockerCli'

const LEASE_MS = 15_000
const MAX_ROWS = 2000
const ID = /^(?:[a-f0-9]{12}|[a-f0-9]{64})$/

export interface FollowReply { output: string; cursor: number; closed: boolean; error?: string }
export type Spawn = (id: string) => { lines(listener: (line: string) => void): void; onClose(listener: () => void): void; kill(): void } | null

const dockerLogs: Spawn = (id) => {
  const docker = dockerExecutable()
  if (!docker) return null
  const child: ChildProcess = spawn(docker, ['--host', dockerHost, 'logs', '--timestamps', '--tail', '250', '--follow', id],
    { cwd: dockerCwd(), env: dockerEnv(), windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] })
  child.on('error', () => undefined)
  return {
    lines(listener) { for (const stream of [child.stdout, child.stderr]) if (stream) createInterface({ input: stream }).on('line', listener) },
    onClose(listener) { child.once('close', listener) },
    kill() { child.kill() }
  }
}

/**
 * One streaming `docker logs --follow` child for the container on screen. The renderer asks with the cursor it already has and
 * receives only new lines; it stops asking when the pane is hidden, and the lease then kills the child.
 */
export function createContainerFollower(start: Spawn = dockerLogs) {
  let current: { id: string; process: NonNullable<ReturnType<Spawn>>; rows: { seq: number; text: string }[]; next: number; closed: boolean } | undefined
  let lease: ReturnType<typeof setTimeout> | undefined

  function stop(): void {
    clearTimeout(lease)
    current?.process.kill()
    current = undefined
  }

  function read(id: unknown, cursor: unknown): FollowReply {
    if (typeof id !== 'string' || !ID.test(id)) return { output: '', cursor: 0, closed: true, error: 'Select a local container.' }
    if (current?.id !== id) {
      stop()
      const process = start(id)
      if (!process) return { output: '', cursor: 0, closed: true, error: 'Docker logs unavailable. Refresh containers or check the logging driver.' }
      const entry = { id, process, rows: [] as { seq: number; text: string }[], next: 0, closed: false }
      process.lines((text) => {
        entry.rows.push({ seq: entry.next++, text })
        if (entry.rows.length > MAX_ROWS) entry.rows.shift()
      })
      process.onClose(() => { entry.closed = true })
      current = entry
    }
    clearTimeout(lease)
    lease = setTimeout(stop, LEASE_MS)
    lease.unref?.()
    const from = typeof cursor === 'number' && Number.isSafeInteger(cursor) && cursor >= 0 ? cursor : 0
    const fresh = current.rows.filter((row) => row.seq >= from)
    return { output: fresh.map((row) => row.text).join('\n'), cursor: current.next, closed: current.closed }
  }

  return { read, stop }
}
