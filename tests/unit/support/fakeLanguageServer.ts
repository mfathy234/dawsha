import { PassThrough } from 'node:stream'
import { createMessageConnection, StreamMessageReader, StreamMessageWriter, type MessageConnection } from 'vscode-jsonrpc/node'
import type { ServerTransport } from '../../../src/main/lsp/host'
import type { ServerSpec } from '../../../src/main/lsp/protocol'

export interface Logged { kind: 'request' | 'notification'; method: string; params: unknown }

export interface FakeServer {
  conn: MessageConnection
  log: Logged[]
  exit(code?: number, stderr?: string): void
  killed: boolean
  methods(kind?: Logged['kind']): string[]
}

export interface FakeOptions {
  sync?: 0 | 1 | 2
  /** Handlers keyed by method; a returned promise keeps the request in flight. */
  handlers?: Record<string, (params: unknown, token: { isCancellationRequested: boolean; onCancellationRequested(listener: () => void): void }) => unknown>
  onStart?(server: FakeServer): void
}

export function fakeLauncher(options: FakeOptions = {}): { launch(spec: ServerSpec): ServerTransport; servers: FakeServer[]; specs: ServerSpec[] } {
  const servers: FakeServer[] = []
  const specs: ServerSpec[] = []
  return {
    servers,
    specs,
    launch(spec) {
      specs.push(spec)
      const toServer = new PassThrough()
      const fromServer = new PassThrough()
      const conn = createMessageConnection(new StreamMessageReader(toServer), new StreamMessageWriter(fromServer))
      const exitListeners: Array<(code: number | null, stderr: string) => void> = []
      const log: Logged[] = []
      const server: FakeServer = {
        conn, log, killed: false,
        exit(code = 1, stderr = '') { for (const listener of exitListeners) listener(code, stderr) },
        methods: (kind) => log.filter((entry) => !kind || entry.kind === kind).map((entry) => entry.method)
      }
      conn.onRequest('initialize', (params) => {
        log.push({ kind: 'request', method: 'initialize', params })
        return { capabilities: { textDocumentSync: options.sync ?? 2 } }
      })
      conn.onRequest('shutdown', () => { log.push({ kind: 'request', method: 'shutdown', params: null }); return null })
      conn.onRequest((method, params, token) => {
        log.push({ kind: 'request', method, params })
        const handler = options.handlers?.[method]
        return handler ? handler(params, token) : null
      })
      conn.onNotification((method: string, params: unknown) => { log.push({ kind: 'notification', method, params }) })
      conn.listen()
      servers.push(server)
      options.onStart?.(server)
      return {
        input: fromServer,
        output: toServer,
        kill: () => { server.killed = true },
        onExit: (listener) => { exitListeners.push(listener) }
      }
    }
  }
}
