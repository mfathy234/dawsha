import * as http from 'node:http'
import * as https from 'node:https'
import { performance } from 'node:perf_hooks'
import type { CookieRow, HttpRequest, HttpResponse, SendFailureCode, SendResult, Timing } from '../../shared/http/types'
import { DEFAULT_SETTINGS } from '../../shared/http/types'
import { applyAuth, digestHeader } from './auth'
import { encodeBody } from './body'
import { cookiesFor, mergeCookies } from './cookies'
import { readResponseBody } from './transportBody'

export interface TransportOptions { signal?: AbortSignal; bodyCapBytes: number; cookies: CookieRow[]; projectDir: string | null }
const emptyTiming = (): Timing => ({ socketMs: 0, dnsMs: 0, tcpMs: 0, tlsMs: 0, ttfbMs: 0, downloadMs: 0, totalMs: 0 })

function connect(url: URL, method: string, headers: Record<string, string>, bytes: Buffer, verify: boolean, signal: AbortSignal, timing: Timing): Promise<http.IncomingMessage> {
  return new Promise((resolve, reject) => {
    const start = performance.now()
    let lookupAt = start
    let connectAt = start
    const send = url.protocol === 'https:' ? https.request : http.request
    const request = send(url, { method, headers, rejectUnauthorized: verify, signal, agent: false }, response => {
      timing.ttfbMs = performance.now() - start
      resolve(response)
    })
    request.on('socket', socket => {
      timing.socketMs = performance.now() - start
      lookupAt = performance.now()
      socket.once('lookup', () => { timing.dnsMs = performance.now() - lookupAt; lookupAt = performance.now() })
      socket.once('connect', () => { timing.tcpMs = performance.now() - lookupAt; connectAt = performance.now() })
      socket.once('secureConnect', () => { timing.tlsMs = performance.now() - connectAt })
    })
    request.on('error', reject)
    request.end(bytes)
  })
}

function failure(error: unknown, signal: AbortSignal | undefined, timedOut: boolean): SendResult {
  const code = (error as NodeJS.ErrnoException).code
  const codes: Record<string, SendFailureCode> = { ECONNREFUSED: 'connection_refused', ENOTFOUND: 'dns', EAI_AGAIN: 'dns', ETIMEDOUT: 'timeout', ERR_INVALID_URL: 'bad_request', ERR_INVALID_PROTOCOL: 'bad_request' }
  const failureCode = timedOut ? 'timeout' : signal?.aborted ? 'cancelled' : code && /CERT|TLS|SSL|SELF_SIGNED/.test(code) ? 'tls' : codes[code ?? ''] ?? 'other'
  return { ok: false, code: failureCode, message: error instanceof Error ? error.message : String(error), logs: [] }
}

export async function sendHttp(request: HttpRequest, options: TransportOptions): Promise<SendResult> {
  const settings = { ...DEFAULT_SETTINGS, ...request.settings }
  const controller = new AbortController()
  let timedOut = false
  const timeout = setTimeout(() => { timedOut = true; controller.abort() }, Math.max(1, settings.timeoutMs))
  const signal = options.signal ? AbortSignal.any([controller.signal, options.signal]) : controller.signal
  const start = performance.now()
  try {
    if (signal.aborted) throw new Error('Request cancelled')
    if (settings.useSystemProxy) return { ok: false, code: 'bad_request', message: 'System proxy support is not available in the direct HTTP transport. Disable Use system proxy to send directly.', logs: [] }
    if (request.kind === 'websocket') return { ok: false, code: 'bad_request', message: 'Use wsConnect for WebSocket requests.', logs: [] }
    const url = new URL(request.url)
    if (!['http:', 'https:'].includes(url.protocol)) return { ok: false, code: 'bad_request', message: 'Only HTTP and HTTPS URLs are supported.', logs: [] }
    for (const param of request.params.filter(p => p.enabled)) url.searchParams.append(param.key, param.value)
    let { bytes, contentType } = await encodeBody(request.body, options.projectDir)
    let method: string = request.kind === 'graphql' || request.body.type === 'graphql' ? 'POST' : request.method
    let headers = Object.fromEntries(request.headers.filter(h => h.enabled).map(h => [h.key.toLowerCase(), h.value]))
    if (contentType && !headers['content-type']) headers['content-type'] = contentType
    if (!headers['accept-encoding']) headers['accept-encoding'] = 'gzip, deflate, br'
    let destination = url
    let jar = [...options.cookies]
    let authAllowed = true
    let challenged = false
    for (let redirects = 0; ; ) {
      const outgoing = { ...headers }
      if (bytes.length) outgoing['content-length'] = String(bytes.length)
      if (authAllowed && !challenged) applyAuth(request.auth, destination, outgoing, method, bytes)
      if (settings.useCookieJar && !outgoing.cookie) { const value = cookiesFor(destination, jar); if (value) outgoing.cookie = value }
      const verify = settings.verifySsl === 'on' || settings.verifySsl === 'auto' && !['localhost', '127.0.0.1', '::1'].includes(destination.hostname.replace(/^\[|\]$/g, ''))
      const timing = emptyTiming()
      const response = await connect(destination, method, outgoing, bytes, verify, signal, timing)
      if (settings.useCookieJar) jar = mergeCookies(destination, response.headers['set-cookie'] ?? [], jar)
      if (response.statusCode === 401 && request.auth.type === 'digest' && authAllowed && !challenged && response.headers['www-authenticate']?.startsWith('Digest ')) {
        response.resume()
        headers.authorization = digestHeader(request.auth, response.headers['www-authenticate'], method, destination, bytes)
        challenged = true
        continue
      }
      const location = response.headers.location
      if (settings.followRedirects && location && [301, 302, 303, 307, 308].includes(response.statusCode ?? 0)) {
        response.resume()
        if (++redirects > settings.maxRedirects) throw new Error('Maximum redirect count exceeded')
        const next = new URL(location, destination)
        if (!['http:', 'https:'].includes(next.protocol)) throw new Error('Redirect URL must use HTTP or HTTPS')
        if (next.origin !== destination.origin) {
          headers = Object.fromEntries(Object.entries(headers).filter(([key]) => !['authorization', 'proxy-authorization', 'cookie', 'host', 'x-api-key', 'x-amz-security-token'].includes(key) && !(request.auth.type === 'apikey' && key === request.auth.key.toLowerCase())))
          authAllowed = false
        }
        if (response.statusCode === 303 && method !== 'HEAD' || [301, 302].includes(response.statusCode ?? 0) && method === 'POST') {
          method = 'GET'; bytes = Buffer.alloc(0)
          delete headers['content-type']; delete headers['content-length']
        }
        destination = next
        continue
      }
      const downloadStart = performance.now()
      const body = await readResponseBody(response, Math.max(0, options.bodyCapBytes))
      timing.downloadMs = performance.now() - downloadStart
      timing.totalMs = performance.now() - start
      const result: HttpResponse = { status: response.statusCode ?? 0, statusText: response.statusMessage ?? '', httpVersion: response.httpVersion, headers: Object.entries(response.headers).flatMap(([key, value]) => (Array.isArray(value) ? value : [value ?? '']).map(item => ({ key, value: String(item), enabled: true }))), ...body, contentType: response.headers['content-type'] ?? '', timing, cookies: settings.useCookieJar ? jar : [], tests: [], logs: [], sent: { method, url: destination.toString(), headers: Object.entries(outgoing).map(([key, value]) => ({ key, value, enabled: true })), bodyPreview: bytes.toString('utf8', 0, 20_000) } }
      return { ok: true, response: result }
    }
  } catch (error) {
    return failure(error, options.signal, timedOut)
  } finally {
    clearTimeout(timeout)
  }
}
