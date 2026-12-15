import { chmod, mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, resolve, sep } from 'node:path'
import { gunzip, inflateRaw } from 'node:zlib'
import { promisify } from 'node:util'
import type { ArchiveKind } from './manifest'

const inflate = promisify(inflateRaw)
const gunzipAsync = promisify(gunzip)
const MAX_ENTRIES = 20_000
const MAX_TOTAL = 600 * 1024 * 1024

export interface ExtractOptions {
  kind: ArchiveKind
  /** Keep only entries below this folder and drop it from their paths. */
  root: string
}

interface Entry { path: string; data: Buffer; mode: number }

/** The path inside the destination, or null when the entry is outside `root`, a folder, or would escape the destination. */
export function entryTarget(dest: string, name: string, root: string): string | null {
  const clean = name.replace(/\\/g, '/')
  if (!clean.startsWith(root) || clean.endsWith('/')) return null
  const rest = clean.slice(root.length)
  if (!rest || rest.startsWith('/') || /^[a-z]:/i.test(rest) || rest.split('/').some((part) => part === '..' || part === '')) return null
  const target = resolve(dest, ...rest.split('/'))
  return target.startsWith(resolve(dest) + sep) ? target : null
}

async function zipEntries(file: Buffer): Promise<Entry[]> {
  let eocd = -1
  for (let at = file.length - 22; at >= Math.max(0, file.length - 65_557); at--) {
    if (file.readUInt32LE(at) === 0x06054b50) { eocd = at; break }
  }
  if (eocd < 0) throw new Error('The download is not a zip archive.')
  const count = file.readUInt16LE(eocd + 10)
  let at = file.readUInt32LE(eocd + 16)
  if (count > MAX_ENTRIES) throw new Error('The archive has too many files.')
  const entries: Entry[] = []
  for (let index = 0; index < count; index++) {
    if (file.readUInt32LE(at) !== 0x02014b50) throw new Error('The zip archive is damaged.')
    const method = file.readUInt16LE(at + 10)
    const packed = file.readUInt32LE(at + 20)
    const nameLength = file.readUInt16LE(at + 28)
    const extraLength = file.readUInt16LE(at + 30)
    const commentLength = file.readUInt16LE(at + 32)
    const external = file.readUInt32LE(at + 38)
    const local = file.readUInt32LE(at + 42)
    const path = file.toString('utf8', at + 46, at + 46 + nameLength)
    at += 46 + nameLength + extraLength + commentLength
    if (path.endsWith('/')) { entries.push({ path, data: Buffer.alloc(0), mode: 0 }); continue }
    if (file.readUInt32LE(local) !== 0x04034b50) throw new Error('The zip archive is damaged.')
    const start = local + 30 + file.readUInt16LE(local + 26) + file.readUInt16LE(local + 28)
    const raw = file.subarray(start, start + packed)
    const data = method === 0 ? Buffer.from(raw) : method === 8 ? await inflate(raw) : null
    if (!data) throw new Error('The zip archive uses an unsupported compression.')
    entries.push({ path, data, mode: (external >>> 16) & 0o777 })
  }
  return entries
}

const octal = (block: Buffer, from: number, length: number): number => parseInt(block.toString('ascii', from, from + length).replace(/\0.*$/, '').trim() || '0', 8)

async function tarEntries(file: Buffer): Promise<Entry[]> {
  const data = await gunzipAsync(file)
  const entries: Entry[] = []
  let pax: string | null = null
  for (let at = 0; at + 512 <= data.length;) {
    const block = data.subarray(at, at + 512)
    if (block.every((byte) => byte === 0)) break
    const size = octal(block, 124, 12)
    const type = String.fromCharCode(block[156] || 48)
    const body = data.subarray(at + 512, at + 512 + size)
    at += 512 + Math.ceil(size / 512) * 512
    if (type === 'x') { pax = /\d+ path=([^\n]+)\n/.exec(body.toString('utf8'))?.[1] ?? null; continue }
    const base = block.toString('utf8', 0, 100).replace(/\0.*$/, '')
    const prefix = block.toString('utf8', 345, 500).replace(/\0.*$/, '')
    const path = pax ?? (prefix ? `${prefix}/${base}` : base)
    pax = null
    if (type === '0' || type === '\0') entries.push({ path, data: Buffer.from(body), mode: octal(block, 100, 8) & 0o777 })
    if (entries.length > MAX_ENTRIES) throw new Error('The archive has too many files.')
  }
  return entries
}

/** Unpacks an archive with Node alone. Paths that leave the destination are skipped; links are never created. */
export async function extractArchive(archive: string, dest: string, options: ExtractOptions): Promise<number> {
  const file = await readFile(archive)
  const entries = options.kind === 'zip' ? await zipEntries(file) : await tarEntries(file)
  let total = 0
  let written = 0
  for (const entry of entries) {
    const target = entryTarget(dest, entry.path, options.root)
    if (!target) continue
    total += entry.data.length
    if (total > MAX_TOTAL) throw new Error('The archive is larger than expected.')
    await mkdir(dirname(target), { recursive: true })
    await writeFile(target, entry.data)
    if (entry.mode & 0o111) await chmod(target, entry.mode | 0o100)
    written++
  }
  return written
}
