import { existsSync, unlinkSync } from 'node:fs'
import { createServer, type Server, type Socket } from 'node:net'
import { tmpdir, userInfo } from 'node:os'
import { join } from 'node:path'
import type { CliReply, CliRequest } from '../shared/cli'

const MAX_REQUEST_BYTES = 64 * 1024
const clients = new WeakMap<Server, Set<Socket>>()

export async function stopCliServer(server: Server): Promise<void> {
  for (const socket of clients.get(server) ?? []) socket.destroy()
  if (!server.listening) return
  await new Promise<void>((resolve) => server.close(() => resolve()))
}

export function pipePath(): string {
  if (process.env.DAWSHA_PIPE) return process.env.DAWSHA_PIPE
  const user = (process.env.USERNAME || process.env.USER || userInfo().username || 'user').replace(/[^A-Za-z0-9_.-]/g, '_')
  if (process.platform === 'win32') return `\\\\.\\pipe\\dawsha-${user}`
  // A Unix socket outside Windows. Keep it short: macOS caps socket paths near 104 bytes.
  return join(process.env.XDG_RUNTIME_DIR || tmpdir(), `dawsha-${user}.sock`)
}

const CREDENTIAL_MAX = 200

function isPaneCredentials(value: unknown): boolean {
  if (typeof value !== 'object' || value === null) return false
  const { id, token } = value as Record<string, unknown>
  return typeof id === 'string' && typeof token === 'string' && id.length <= CREDENTIAL_MAX && token.length <= CREDENTIAL_MAX
}

export function isCliRequest(value: unknown): value is CliRequest {
  if (typeof value !== 'object' || value === null) return false
  const request = value as Record<string, unknown>
  return (
    Array.isArray(request.args) &&
    request.args.every((a) => typeof a === 'string') &&
    typeof request.cwd === 'string' &&
    (request.leadGoal === undefined || typeof request.leadGoal === 'string') &&
    (request.tty === undefined || typeof request.tty === 'boolean') &&
    (request.pane === undefined || isPaneCredentials(request.pane))
  )
}

export function startCliServer(run: (request: CliRequest) => Promise<CliReply>, path: string = pipePath()): Server {
  const sockets = new Set<Socket>()
  const server = createServer((socket) => {
    sockets.add(socket)
    socket.once('close', () => sockets.delete(socket))
    let buffer = ''
    let handled = false
    const reply = (value: CliReply): void => {
      if (socket.destroyed) return
      socket.end(`${JSON.stringify(value)}\n`)
    }
    socket.setEncoding('utf8')
    socket.on('error', () => undefined)
    socket.on('data', (chunk: string) => {
      if (handled) return
      buffer += chunk
      if (buffer.length > MAX_REQUEST_BYTES) {
        handled = true
        reply({ ok: false, exit: 2, out: 'dawsha: request too large.' })
        return
      }
      const end = buffer.indexOf('\n')
      if (end < 0) return
      handled = true
      let request: unknown
      try {
        request = JSON.parse(buffer.slice(0, end))
      } catch {
        reply({ ok: false, exit: 2, out: 'dawsha: could not read the request.' })
        return
      }
      if (!isCliRequest(request)) {
        reply({ ok: false, exit: 2, out: 'dawsha: could not read the request.' })
        return
      }
      run(request).then(reply, (error: unknown) => reply({ ok: false, exit: 1, out: `dawsha: ${(error as Error).message}` }))
    })
  })
  clients.set(server, sockets)
  server.on('error', () => undefined)
  // Only one Dawsha runs at a time (single-instance lock), so a socket file left here is from a crash.
  if (process.platform !== 'win32' && existsSync(path)) {
    try { unlinkSync(path) } catch { /* listen reports the failure */ }
  }
  server.listen(path)
  return server
}
