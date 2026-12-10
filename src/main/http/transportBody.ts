import { open, unlink, type FileHandle } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { randomUUID } from 'node:crypto'
import { createBrotliDecompress, createGunzip, createInflate } from 'node:zlib'
import type { IncomingMessage } from 'node:http'

const HARD_LIMIT_FLOOR = 256 * 1024 * 1024
export const absoluteBodyLimit = (cap: number): number => Math.max(cap * 10, HARD_LIMIT_FLOOR)

export async function readResponseBody(response: IncomingMessage, cap: number, hardLimit = absoluteBodyLimit(cap)): Promise<{ bodyText: string | null; bodyFile: string | null; bodyBytes: number }> {
  const encoding = response.headers['content-encoding']?.toLowerCase()
  const decoder = encoding === 'gzip' ? createGunzip() : encoding === 'deflate' ? createInflate() : encoding === 'br' ? createBrotliDecompress() : null
  const stream = decoder ? response.pipe(decoder) : response
  if (decoder) response.on('error', error => decoder.destroy(error))
  const contentType = response.headers['content-type'] ?? ''
  const text = !contentType || /(?:text\/|json|xml|javascript|graphql|urlencoded|svg)/i.test(contentType)
  const chunks: Buffer[] = []
  let bodyBytes = 0
  let bodyFile: string | null = null
  let handle: FileHandle | undefined
  try {
    for await (const chunk of stream) {
      const bytes = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk)
      bodyBytes += bytes.length
      if (bodyBytes > hardLimit) {
        stream.destroy()
        response.destroy()
        throw Object.assign(new Error(`Response body exceeded the ${hardLimit} byte limit`), { code: 'ERR_RESPONSE_TOO_LARGE' })
      }
      if (!handle && (!text || bodyBytes > cap)) {
        bodyFile = join(tmpdir(), `dawsha-http-${randomUUID()}.body`)
        handle = await open(bodyFile, 'wx', 0o600)
        for (const previous of chunks) await handle.write(previous)
        chunks.length = 0
      }
      if (handle) await handle.write(bytes)
      else chunks.push(bytes)
    }
    return { bodyText: bodyFile ? null : Buffer.concat(chunks).toString('utf8'), bodyFile, bodyBytes }
  } catch (error) {
    await handle?.close()
    handle = undefined
    if (bodyFile) await unlink(bodyFile).catch(() => {})
    throw error
  } finally {
    await handle?.close()
  }
}
