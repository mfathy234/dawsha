import { chmod, mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, resolve, sep } from 'node:path'
import { createReadStream } from 'node:fs'
import { createGunzip, inflateRaw } from 'node:zlib'
import { promisify } from 'node:util'
import type { ArchiveKind } from './manifest'

const inflate = promisify(inflateRaw)
const MAX_ENTRIES = 20_000
const MAX_TOTAL = 600 * 1024 * 1024
const TOO_BIG = 'The archive is larger than expected.'

export interface ExtractOptions {
  kind: ArchiveKind
  /** Keep only entries below this folder and drop it from their paths. */
  root: string
  /** Most bytes the archive may inflate to in total; defaults to 600 MB. */
  maxTotal?: number
  /** Most bytes any one file may inflate to; defaults to `maxTotal`. */
  maxEntry?: number
}

interface Entry { path: string; data: Buffer; mode: number }
type Wanted = (path: string) => boolean

class Budget {
  private used = 0
  constructor(readonly total: number, readonly entry: number) {}
  left(): number { return this.total - this.used }
  take(bytes: number): void {
    this.used += bytes
    if (this.used > this.total) throw new Error(TOO_BIG)
  }
}

/** The path inside the destination, or null when the entry is outside `root`, a folder, or would escape the destination. */
export function entryTarget(dest: string, name: string, root: string): string | null {
  const clean = name.replace(/\\/g, '/')
  if (!clean.startsWith(root) || clean.endsWith('/')) return null
  const rest = clean.slice(root.length)
  if (!rest || rest.startsWith('/') || /^[a-z]:/i.test(rest) || rest.split('/').some((part) => part === '..' || part === '')) return null
  const target = resolve(dest, ...rest.split('/'))
  return target.startsWith(resolve(dest) + sep) ? target : null
}

async function* zipEntries(file: Buffer, wanted: Wanted, budget: Budget): AsyncGenerator<Entry> {
  let eocd = -1
  for (let at = file.length - 22; at >= Math.max(0, file.length - 65_557); at--) {
    if (file.readUInt32LE(at) === 0x06054b50) { eocd = at; break }
  }
  if (eocd < 0) throw new Error('The download is not a zip archive.')
  const count = file.readUInt16LE(eocd + 10)
  let at = file.readUInt32LE(eocd + 16)
  if (count > MAX_ENTRIES) throw new Error('The archive has too many files.')
  for (let index = 0; index < count; index++) {
    if (file.readUInt32LE(at) !== 0x02014b50) throw new Error('The zip archive is damaged.')
    const method = file.readUInt16LE(at + 10)
    const packed = file.readUInt32LE(at + 20)
    const declared = file.readUInt32LE(at + 24)
    const nameLength = file.readUInt16LE(at + 28)
    const extraLength = file.readUInt16LE(at + 30)
    const commentLength = file.readUInt16LE(at + 32)
    const external = file.readUInt32LE(at + 38)
    const local = file.readUInt32LE(at + 42)
    const path = file.toString('utf8', at + 46, at + 46 + nameLength)
    at += 46 + nameLength + extraLength + commentLength
    if (path.endsWith('/') || !wanted(path)) continue
    if (file.readUInt32LE(local) !== 0x04034b50) throw new Error('The zip archive is damaged.')
    if (method !== 0 && method !== 8) throw new Error('The zip archive uses an unsupported compression.')
    if (declared > budget.entry || declared > budget.left()) throw new Error(TOO_BIG)
    const start = local + 30 + file.readUInt16LE(local + 26) + file.readUInt16LE(local + 28)
    const raw = file.subarray(start, start + packed)
    const cap = Math.min(budget.entry, budget.left())
    let data: Buffer
    if (method === 0) {
      if (raw.length > cap) throw new Error(TOO_BIG)
      data = Buffer.from(raw)
    } else {
      try { data = await inflate(raw, { maxOutputLength: Math.max(1, cap) }) } catch (error) {
        throw (error as NodeJS.ErrnoException).code === 'ERR_BUFFER_TOO_LARGE' ? new Error(TOO_BIG) : error
      }
    }
    budget.take(data.length)
    yield { path, data, mode: (external >>> 16) & 0o777 }
  }
}

const octal = (block: Buffer, from: number, length: number): number => parseInt(block.toString('ascii', from, from + length).replace(/\0.*$/, '').trim() || '0', 8)

async function* tarEntries(archive: string, wanted: Wanted, budget: Budget): AsyncGenerator<Entry> {
  const source = createReadStream(archive)
  const inflated = createGunzip()
  source.on('error', (error) => inflated.destroy(error))
  source.pipe(inflated)
  let buffer: Buffer = Buffer.alloc(0)
  let phase: 'header' | 'body' | 'pad' = 'header'
  let left = 0
  let padLeft = 0
  let keep = false
  let parts: Buffer[] = []
  let pax: string | null = null
  let seen = 0
  let path = ''
  let type = '0'
  let mode = 0
  try {
    for await (const chunk of inflated as AsyncIterable<Buffer>) {
      budget.take(chunk.length)
      buffer = buffer.length ? Buffer.concat([buffer, chunk]) : chunk
      for (;;) {
        if (phase === 'header') {
          if (buffer.length < 512) break
          const block = buffer.subarray(0, 512)
          buffer = buffer.subarray(512)
          if (block.every((byte) => byte === 0)) return
          left = octal(block, 124, 12)
          padLeft = (512 - (left % 512)) % 512
          type = String.fromCharCode(block[156] || 48)
          mode = octal(block, 100, 8) & 0o777
          const base = block.toString('utf8', 0, 100).replace(/\0.*$/, '')
          const prefix = block.toString('utf8', 345, 500).replace(/\0.*$/, '')
          path = pax ?? (prefix ? `${prefix}/${base}` : base)
          if (type !== 'x') pax = null
          if (++seen > MAX_ENTRIES) throw new Error('The archive has too many files.')
          keep = type === 'x' || ((type === '0' || type === '\0') && wanted(path))
          if (keep && left > (type === 'x' ? 1024 * 1024 : budget.entry)) throw new Error(TOO_BIG)
          parts = []
          phase = 'body'
        }
        if (phase === 'body') {
          const take = Math.min(buffer.length, left)
          if (take > 0) {
            if (keep) parts.push(Buffer.from(buffer.subarray(0, take)))
            buffer = buffer.subarray(take)
            left -= take
          }
          if (left > 0) break
          const body = Buffer.concat(parts)
          parts = []
          if (type === 'x') pax = /\d+ path=([^\n]+)\n/.exec(body.toString('utf8'))?.[1] ?? null
          phase = 'pad'
          if (keep && type !== 'x') yield { path, data: body, mode }
        }
        if (phase === 'pad') {
          const skip = Math.min(buffer.length, padLeft)
          buffer = buffer.subarray(skip)
          padLeft -= skip
          if (padLeft > 0) break
          phase = 'header'
        }
      }
    }
  } finally {
    inflated.destroy()
    source.destroy()
  }
}

/** Unpacks an archive with Node alone. Paths that leave the destination are skipped; links are never created. Size limits are enforced while inflating, so an oversized archive stops early. */
export async function extractArchive(archive: string, dest: string, options: ExtractOptions): Promise<number> {
  const maxTotal = options.maxTotal ?? MAX_TOTAL
  const budget = new Budget(maxTotal, Math.min(options.maxEntry ?? maxTotal, maxTotal))
  const wanted: Wanted = (name) => entryTarget(dest, name, options.root) !== null
  const entries = options.kind === 'zip' ? zipEntries(await readFile(archive), wanted, budget) : tarEntries(archive, wanted, budget)
  let written = 0
  for await (const entry of entries) {
    const target = entryTarget(dest, entry.path, options.root)
    if (!target) continue
    await mkdir(dirname(target), { recursive: true })
    await writeFile(target, entry.data)
    if (entry.mode & 0o111) await chmod(target, entry.mode | 0o100)
    written++
  }
  return written
}
