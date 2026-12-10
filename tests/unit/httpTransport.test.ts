import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { createServer, type Server } from 'node:http'
import { brotliCompressSync, deflateSync, gzipSync } from 'node:zlib'
import { mkdtemp, readFile, rm, unlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { sendHttp } from '../../src/main/http/transport'
import type { HttpRequest } from '../../src/shared/http/types'

const req = (url: string, patch: Partial<HttpRequest> = {}): HttpRequest => ({ id: 'r', name: 'Request', kind: 'http', method: 'GET', url, params: [], pathVariables: [], headers: [], body: { type: 'none' }, auth: { type: 'none' }, scripts: { preRequest: '', postResponse: '' }, settings: {}, examples: [], ...patch })
const options = { bodyCapBytes: 1024, cookies: [], projectDir: null }
let server: Server
let base: string
beforeAll(async () => {
  server = createServer((request, response) => {
    if (request.url === '/slow') { setTimeout(() => response.end('slow'), 200); return }
    if (request.url === '/redirect') { response.writeHead(302, { Location: '/gzip', 'Set-Cookie': 'token=value; Path=/; HttpOnly' }); response.end(); return }
    if (request.url === '/gzip') { response.writeHead(201, { 'Content-Encoding': 'gzip', 'Content-Type': 'application/json' }); response.end(gzipSync('{"ok":true}')); return }
    if (request.url === '/large') { response.end('a'.repeat(4096)); return }
    if (request.url === '/br' || request.url === '/deflate') { const br = request.url === '/br'; response.setHeader('Content-Encoding', br ? 'br' : 'deflate'); response.end(br ? brotliCompressSync('compressed') : deflateSync('compressed')); return }
    if (request.url === '/digest' && !request.headers.authorization) { response.writeHead(401, { 'WWW-Authenticate': 'Digest realm="test", nonce="nonce", qop="auth", algorithm=SHA-256' }); response.end(); return }
    let data = ''
    request.on('data', chunk => { data += chunk.toString() })
    request.on('end', () => { response.setHeader('Content-Type', 'application/json'); response.end(JSON.stringify({ body: data, headers: request.headers, url: request.url, method: request.method })) })
  })
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  base = `http://127.0.0.1:${(server.address() as { port: number }).port}`
})
afterAll(async () => { await new Promise<void>(resolve => server.close(() => resolve())) })
describe('HTTP transport', () => {
  it('follows redirects, merges cookies, decompresses and records timing', async () => {
    const result = await sendHttp(req(`${base}/redirect`), options)
    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.response.status).toBe(201)
    expect(result.response.bodyText).toBe('{"ok":true}')
    expect(result.response.cookies[0].name).toBe('token')
    expect(result.response.timing.totalMs).toBeGreaterThan(0)
  })
  it('moves bodies over the memory cap into a temporary file without losing bytes', async () => {
    const result = await sendHttp(req(`${base}/large`), options)
    expect(result.ok).toBe(true)
    if (!result.ok) return
    expect(result.response.bodyText).toBeNull()
    expect(result.response.bodyBytes).toBe(4096)
    expect(await readFile(result.response.bodyFile!, 'utf8')).toBe('a'.repeat(4096))
    await unlink(result.response.bodyFile!)
  })
  it('sends GraphQL JSON and basic authentication', async () => {
    const result = await sendHttp(req(`${base}/echo`, { kind: 'graphql', body: { type: 'graphql', query: '{ me { id } }', variables: '{"x":1}' }, auth: { type: 'basic', username: 'u', password: 'p' } }), options)
    expect(result.ok).toBe(true)
    if (!result.ok) return
    const echo = JSON.parse(result.response.bodyText!)
    expect(echo.method).toBe('POST')
    expect(JSON.parse(echo.body).variables).toEqual({ x: 1 })
    expect(echo.headers.authorization).toBe('Basic dTpw')
  })
  it('returns timeout and cancellation failures', async () => {
    expect(await sendHttp(req(`${base}/slow`, { settings: { timeoutMs: 10 } }), options)).toMatchObject({ ok: false, code: 'timeout' })
    const controller = new AbortController()
    const pending = sendHttp(req(`${base}/slow`), { ...options, signal: controller.signal })
    controller.abort()
    expect(await pending).toMatchObject({ ok: false, code: 'cancelled' })
  })
  it('decompresses deflate and Brotli', async () => {
    for (const encoding of ['deflate', 'br']) {
      const result = await sendHttp(req(`${base}/${encoding}`), options)
      expect(result.ok && result.response.bodyText).toBe('compressed')
    }
  })
  it('sends multipart files, binary files and URL encoded forms', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'dawsha-http-upload-'))
    await writeFile(join(dir, 'file.txt'), 'file contents')
    try {
      const form = await sendHttp(req(`${base}/echo`, { method: 'POST', body: { type: 'form', fields: [{ key: 'file', value: 'file.txt', type: 'file', enabled: true }, { key: 'name', value: 'test', type: 'text', enabled: true }] } }), { ...options, bodyCapBytes: 10000, projectDir: dir })
      expect(form.ok && JSON.parse(form.response.bodyText!).body).toContain('file contents')
      expect(form.ok && JSON.parse(form.response.bodyText!).headers['content-type']).toContain('multipart/form-data; boundary=')
      const binary = await sendHttp(req(`${base}/echo`, { method: 'PUT', body: { type: 'binary', file: 'file.txt' } }), { ...options, projectDir: dir })
      expect(binary.ok && JSON.parse(binary.response.bodyText!).body).toBe('file contents')
      const urlencoded = await sendHttp(req(`${base}/echo`, { method: 'POST', body: { type: 'urlencoded', fields: [{ key: 'a', value: 'hello world', enabled: true }] } }), options)
      expect(urlencoded.ok && JSON.parse(urlencoded.response.bodyText!).body).toBe('a=hello+world')
    } finally { await rm(dir, { recursive: true, force: true }) }
  })
  it('answers digest challenges and signs AWS requests', async () => {
    const digest = await sendHttp(req(`${base}/digest`, { auth: { type: 'digest', username: 'user', password: 'password' } }), options)
    expect(digest.ok && JSON.parse(digest.response.bodyText!).headers.authorization).toMatch(/^Digest .*algorithm=SHA-256.*qop=auth/)
    const aws = await sendHttp(req(`${base}/echo`, { auth: { type: 'aws', accessKey: 'access', secretKey: 'secret', region: 'us-east-1', service: 'execute-api', sessionToken: 'session' } }), { ...options, bodyCapBytes: 10000 })
    expect(aws.ok && JSON.parse(aws.response.bodyText!).headers.authorization).toMatch(/^AWS4-HMAC-SHA256 Credential=access\//)
    expect(aws.ok && JSON.parse(aws.response.bodyText!).headers['x-amz-security-token']).toBe('session')
  })
  it('strips credentials on cross origin redirects', async () => {
    const redirect = createServer((_request, response) => { response.writeHead(302, { Location: `${base}/echo` }); response.end() })
    await new Promise<void>(resolve => redirect.listen(0, '127.0.0.1', resolve))
    try {
      const url = `http://127.0.0.1:${(redirect.address() as { port: number }).port}`
      const result = await sendHttp(req(url, { auth: { type: 'bearer', token: 'private' }, headers: [{ key: 'Cookie', value: 'private=cookie', enabled: true }] }), options)
      expect(result.ok).toBe(true)
      if (result.ok) {
        expect(JSON.parse(result.response.bodyText!).headers.authorization).toBeUndefined()
        expect(JSON.parse(result.response.bodyText!).headers.cookie).toBeUndefined()
      }
    } finally { await new Promise<void>(resolve => redirect.close(() => resolve())) }
  })
  it.skip('accepts self-signed localhost TLS in auto mode (no certificate fixture or certificate generator exists in this repository)', () => {})
})
