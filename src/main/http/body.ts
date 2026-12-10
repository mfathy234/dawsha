import { readFile } from 'node:fs/promises'
import { basename, resolve } from 'node:path'
import { randomUUID } from 'node:crypto'
import type { RequestBody } from '../../shared/http/types'

export async function encodeBody(body: RequestBody, projectDir: string | null): Promise<{ bytes: Buffer; contentType?: string }> {
  const file = (path: string) => readFile(resolve(projectDir ?? process.cwd(), path))
  switch (body.type) {
    case 'none': return { bytes: Buffer.alloc(0) }
    case 'raw': return { bytes: Buffer.from(body.text), contentType: { json: 'application/json', text: 'text/plain', xml: 'application/xml', html: 'text/html', javascript: 'application/javascript' }[body.language] }
    case 'binary': return { bytes: await file(body.file), contentType: 'application/octet-stream' }
    case 'urlencoded': return { bytes: Buffer.from(new URLSearchParams(body.fields.filter(f => f.enabled).map(f => [f.key, f.value])).toString()), contentType: 'application/x-www-form-urlencoded' }
    case 'graphql': return { bytes: Buffer.from(JSON.stringify({ query: body.query, variables: body.variables.trim() ? JSON.parse(body.variables) : {} })), contentType: 'application/json' }
    case 'form': {
      const boundary = `----dawsha-${randomUUID()}`
      const chunks: Buffer[] = []
      const quote = (text: string) => text.replace(/[\r\n"\\]/g, '_')
      for (const field of body.fields.filter(f => f.enabled)) {
        const filename = field.type === 'file' ? `; filename="${quote(basename(field.value))}"\r\nContent-Type: application/octet-stream` : ''
        chunks.push(Buffer.from(`--${boundary}\r\nContent-Disposition: form-data; name="${quote(field.key)}"${filename}\r\n\r\n`))
        chunks.push(field.type === 'file' ? await file(field.value) : Buffer.from(field.value))
        chunks.push(Buffer.from('\r\n'))
      }
      chunks.push(Buffer.from(`--${boundary}--\r\n`))
      return { bytes: Buffer.concat(chunks), contentType: `multipart/form-data; boundary=${boundary}` }
    }
  }
}
