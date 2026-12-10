import { afterEach, describe, expect, it } from 'vitest'
import { createServer, request as httpRequest, type IncomingMessage, type Server } from 'node:http'
import { gzipSync, brotliCompressSync } from 'node:zlib'
import { absoluteBodyLimit, readResponseBody } from '../../src/main/http/transportBody'

let server: Server | undefined
afterEach(async () => { server?.closeAllConnections(); await new Promise<void>(resolve => server ? server.close(() => resolve()) : resolve()); server = undefined })

async function fetchResponse(handler: (path: string) => { encoding?: string; body: Buffer }): Promise<IncomingMessage> {
  server = createServer((req, res) => {
    const { encoding, body } = handler(req.url ?? '/')
    res.writeHead(200, { 'content-type': 'text/plain', ...(encoding ? { 'content-encoding': encoding } : {}) }); res.end(body)
  })
  await new Promise<void>(resolve => server!.listen(0, '127.0.0.1', resolve))
  const port = (server.address() as { port: number }).port
  return new Promise((resolve, reject) => { httpRequest({ host: '127.0.0.1', port, path: '/' }, resolve).on('error', reject).end() })
}

describe('absolute response limit', () => {
  it('is at least 256 MB and ten times the cap', () => {
    expect(absoluteBodyLimit(1024)).toBe(256 * 1024 * 1024)
    expect(absoluteBodyLimit(100 * 1024 * 1024)).toBe(1000 * 1024 * 1024)
  })
  it.each([['gzip', gzipSync], ['br', brotliCompressSync]] as const)('aborts a %s bomb after decompression', async (encoding, compress) => {
    const bomb = compress(Buffer.alloc(4 * 1024 * 1024, 'a'))
    expect(bomb.length).toBeLessThan(100 * 1024)
    const response = await fetchResponse(() => ({ encoding, body: bomb }))
    await expect(readResponseBody(response, 1024, 64 * 1024)).rejects.toMatchObject({ code: 'ERR_RESPONSE_TOO_LARGE' })
  })
  it('reads bodies under the limit normally', async () => {
    const response = await fetchResponse(() => ({ encoding: 'gzip', body: gzipSync('hello world') }))
    expect(await readResponseBody(response, 1024, 64 * 1024)).toMatchObject({ bodyText: 'hello world', bodyBytes: 11 })
  })
})
