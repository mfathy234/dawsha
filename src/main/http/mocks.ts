import { createServer, type Server, type IncomingHttpHeaders } from 'node:http'
import type { Collection, HttpRequest, MockHit, MockServer, SavedExample } from '../../shared/http/types'

function requestPath(request: HttpRequest): string {
  const raw = request.url.replace(/\{\{[^{}]+\}\}/g, 'placeholder')
  try { return new URL(raw).pathname } catch { return raw.replace(/^placeholder/, '').split('?')[0] || '/' }
}

export function matchExample(collection: Collection, method: string, url: URL, headers: IncomingHttpHeaders, body: string): { request: HttpRequest; example: SavedExample } | null {
  for (const request of Object.values(collection.requests)) {
    if (request.method !== method) continue
    const expected = requestPath(request).split('/'); const actual = url.pathname.split('/')
    if (expected.length !== actual.length || expected.some((part, i) => !part.startsWith(':') && part !== actual[i])) continue
    for (const example of request.examples) {
      const rule = example.match
      if (rule?.header?.enabled && headers[rule.header.key.toLowerCase()] !== rule.header.value) continue
      if (rule?.query?.enabled && url.searchParams.get(rule.query.key) !== rule.query.value) continue
      if (rule?.bodyContains && !body.includes(rule.bodyContains)) continue
      return { request, example }
    }
  }
  return null
}

const LOG_LIMIT = 200
const MAX_REQUEST_BYTES = 10 * 1024 * 1024

export class MockServers {
  private servers = new Map<string, Server>()
  private logs = new Map<string, MockHit[]>()
  private delays = new Set<ReturnType<typeof setTimeout>>()
  constructor(private readonly collection: (project: string | null, id: string) => Promise<Collection>, private readonly hit: (id: string, hit: MockHit) => void) {}

  async start(mock: MockServer, projectDir: string | null): Promise<MockServer> {
    if (this.servers.has(mock.id)) throw new Error('Mock server is already running')
    if (!Number.isInteger(mock.port) || mock.port < 0 || mock.port > 65535 || !Number.isFinite(mock.delayMs) || mock.delayMs < 0 || mock.delayMs > 3600000) throw new Error('Invalid mock port or delay')
    let collection = await this.collection(projectDir, mock.collectionId)
    const server = createServer((req, res) => {
      let body = ''; let bytes = 0
      req.on('data', chunk => { bytes += chunk.length; if (bytes > MAX_REQUEST_BYTES) req.destroy(); else body += chunk.toString() })
      req.on('error', () => res.destroy())
      req.on('end', () => void (async () => {
        try { collection = await this.collection(projectDir, mock.collectionId) } catch { /* The last loaded collection keeps serving. */ }
        let url: URL
        try { url = new URL(req.url ?? '/', 'http://127.0.0.1') } catch { res.writeHead(400).end('Invalid URL'); return }
        const matched = matchExample(collection, req.method ?? 'GET', url, req.headers, body)
        const respond = (): void => {
          if (res.destroyed) return
          if (matched) {
            const { example } = matched
            for (const header of example.headers) if (header.enabled) { try { res.setHeader(header.key, header.value) } catch { /* Invalid imported header is ignored. */ } }
            res.writeHead(example.status >= 100 && example.status <= 599 ? example.status : 200).end(example.body)
          } else {
            res.writeHead(404, { 'content-type': 'text/plain' }).end(`No matching example. Available routes:\n${Object.values(collection.requests).map(r => `${r.method} ${requestPath(r)}`).join('\n')}`)
          }
          const entry: MockHit = { at: Date.now(), method: req.method ?? 'GET', path: url.pathname, status: matched?.example.status ?? 404, exampleName: matched?.example.name ?? null }
          const log = this.logs.get(mock.id) ?? []
          log.unshift(entry)
          if (log.length > LOG_LIMIT) log.length = LOG_LIMIT
          this.logs.set(mock.id, log)
          this.hit(mock.id, entry)
        }
        if (mock.delayMs) { const timer = setTimeout(() => { this.delays.delete(timer); respond() }, mock.delayMs); this.delays.add(timer) } else respond()
      })())
    })
    await new Promise<void>((resolve, reject) => { server.once('error', reject); server.listen(mock.port, '127.0.0.1', () => { server.removeListener('error', reject); resolve() }) })
    this.servers.set(mock.id, server)
    const address = server.address()
    return { ...mock, running: true, port: typeof address === 'object' && address ? address.port : mock.port }
  }
  async stop(id: string): Promise<void> {
    const server = this.servers.get(id); if (!server) return
    this.servers.delete(id); server.closeAllConnections()
    await new Promise<void>(resolve => server.close(() => resolve()))
  }
  log(id: string): MockHit[] { return [...(this.logs.get(id) ?? [])] }
  forget(id: string): void { this.logs.delete(id) }
  isRunning(id: string): boolean { return this.servers.has(id) }
  async close(): Promise<void> { for (const timer of this.delays) clearTimeout(timer); this.delays.clear(); await Promise.all([...this.servers.keys()].map(id => this.stop(id))) }
}
