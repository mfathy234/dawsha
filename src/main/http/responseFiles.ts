import { createReadStream } from 'node:fs'
import { open, rename, rm } from 'node:fs/promises'
import { randomUUID } from 'node:crypto'

/** Byte-based redaction preserves binary payloads and secrets crossing stream chunks. */
export async function redactResponseFile(file: string, secrets: string[]): Promise<void> {
  const variants = [...new Set(secrets.filter(Boolean).flatMap(value => [value, encodeURIComponent(value), encodeURI(value), encodeURIComponent(value).replace(/%20/g, '+'), JSON.stringify(value).slice(1, -1)]))]
    .sort((a, b) => b.length - a.length).map(value => Buffer.from(value))
  if (!variants.length) return
  const overlap = Math.max(...variants.map(value => value.length))
  const temporary = `${file}.${randomUUID()}.tmp`
  const output = await open(temporary, 'wx', 0o600)
  let carry = Buffer.alloc(0)
  const write = async (chunk: Buffer, final: boolean): Promise<void> => {
    const data = Buffer.concat([carry, chunk]); const limit = final ? data.length : Math.max(0, data.length - overlap + 1)
    const parts: Buffer[] = []; let index = 0; let start = 0
    while (index < limit) {
      const found = variants.find(value => data.subarray(index, index + value.length).equals(value))
      if (found) { parts.push(data.subarray(start, index), Buffer.from('••••')); index += found.length; start = index }
      else index++
    }
    parts.push(data.subarray(start, index)); await output.write(Buffer.concat(parts)); carry = Buffer.from(data.subarray(index))
  }
  try {
    for await (const chunk of createReadStream(file)) await write(chunk as Buffer, false)
    await write(Buffer.alloc(0), true); await output.close(); await rename(temporary, file)
  } catch (error) { await output.close().catch(() => undefined); await rm(temporary, { force: true }); throw error }
}
