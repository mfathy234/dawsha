import { createReadStream } from 'node:fs'
import { open, rename, rm } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'
import { secretVariants } from '../../shared/http/variables'

/** Byte-based redaction preserves binary payloads and secrets crossing stream chunks. */
export async function redactResponseFile(file: string, secrets: string[]): Promise<void> {
  const variants = secretVariants(secrets).map(value => Buffer.from(value))
  if (!variants.length) return
  const overlap = variants.reduce((size, value) => Math.max(size, value.length), 0)
  const pattern = new RegExp(variants.map(value => value.toString('latin1').replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|'), 'g')
  const temporary = `${file}.${randomUUID()}.tmp`
  const output = await open(temporary, 'wx', 0o600)
  let carry = Buffer.alloc(0)
  const write = async (chunk: Buffer, final: boolean): Promise<void> => {
    const data = Buffer.concat([carry, chunk]); const limit = final ? data.length : Math.max(0, data.length - overlap + 1)
    const parts: Buffer[] = []; let cursor = 0
    const text = data.toString('latin1'); pattern.lastIndex = 0
    let match: RegExpExecArray | null
    while ((match = pattern.exec(text)) && match.index < limit) {
      parts.push(data.subarray(cursor, match.index), Buffer.from('••••')); cursor = match.index + match[0].length
    }
    const consumed = Math.max(cursor, limit)
    parts.push(data.subarray(cursor, consumed)); await output.write(Buffer.concat(parts)); carry = Buffer.from(data.subarray(consumed))
  }
  try {
    for await (const chunk of createReadStream(file)) await write(chunk as Buffer, false)
    await write(Buffer.alloc(0), true); await output.close(); await rename(temporary, file)
  } catch (error) { await output.close().catch(() => undefined); await rm(temporary, { force: true }); throw error }
}
