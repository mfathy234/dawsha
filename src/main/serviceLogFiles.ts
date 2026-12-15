import { randomUUID } from 'node:crypto'
import { constants } from 'node:fs'
import { lstat, open, realpath, readdir, type FileHandle } from 'node:fs/promises'
import { basename, dirname, isAbsolute, join } from 'node:path'

const TAIL_BYTES = 128 * 1024
const MAX_SELECTIONS = 32

function localPath(path: string): boolean {
  if (!isAbsolute(path) || /^[\\/]{2}/.test(path)) return false
  return process.platform !== 'win32' || /^[a-z]:[\\/][^:]+$/i.test(path)
}

async function regularFile(path: string) {
  const info = await lstat(path, { bigint: true })
  if (!info.isFile() || info.nlink !== 1n) throw new Error('Not a regular log file')
  return info
}

function utf16le(sample: Buffer): boolean {
  if (sample[0] === 0xff && sample[1] === 0xfe) return true
  let zeros = 0
  for (let i = 1; i < sample.length; i += 2) if (sample[i] === 0) zeros++
  return zeros > sample.length / 5
}

async function tail(handle: FileHandle, size: number): Promise<string> {
  const sample = Buffer.alloc(Math.min(size, 128))
  const header = await handle.read(sample, 0, sample.length, 0)
  const wide = utf16le(sample.subarray(0, header.bytesRead))
  const end = wide ? size - size % 2 : size
  const start = Math.max(0, end - TAIL_BYTES)
  const bytes = Buffer.alloc(end - start)
  const { bytesRead } = await handle.read(bytes, 0, bytes.length, start)
  let offset = 0
  if (start && wide && bytesRead >= 2 && (bytes.readUInt16LE(0) & 0xfc00) === 0xdc00) offset = 2
  if (start && !wide) {
    while (offset < bytesRead && (bytes[offset] & 0xc0) === 0x80) offset++
  }
  return bytes.toString(wide ? 'utf16le' : 'utf8', offset, bytesRead).replace(/^\uFEFF/, '')
}

// Reopen on each refresh to follow rotation. A replacement must still be a regular file at the selected location.
async function readTail(path: string): Promise<string> {
  const before = await regularFile(path)
  if (await realpath(path) !== path) throw new Error('Log path changed')
  const handle = await open(path, constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0) | (constants.O_NONBLOCK ?? 0))
  try {
    const info = await handle.stat({ bigint: true })
    if (!info.isFile() || info.nlink !== 1n || info.dev !== before.dev || info.ino !== before.ino) {
      throw new Error('Log changed during open')
    }
    return await tail(handle, Number(info.size))
  } finally {
    await handle.close()
  }
}

/** Suggest a location only. A native picker still confirms the exact file. */
export async function suggestLog(command: string): Promise<string | undefined> {
  const tokens = command.match(/"[^"]+"|[^\s"]+/g)?.slice(0, 2).map(s => s.replace(/^"|"$/g, ''))
  const app = tokens?.[0] && /^dotnet(?:\.exe)?$/i.test(basename(tokens[0])) ? tokens[1] : tokens?.[0]
  if (!app || !localPath(app)) return
  const output = dirname(app)
  const bin = dirname(dirname(output))
  if (basename(bin).toLowerCase() !== 'bin') return
  let newest = 0
  let candidate: string | undefined
  for (const root of [dirname(bin), output]) {
    const folder = join(root, 'logs')
    try {
      if (!(await lstat(folder)).isDirectory() || !localPath(await realpath(folder))) continue
      const names = (await readdir(folder, { withFileTypes: true }))
        .filter(f => f.isFile() && /(?:\.log$|^log.*\.txt$|^errorlog$)/i.test(f.name)).slice(-128)
      for (const entry of names) {
        const path = join(folder, entry.name)
        const info = await regularFile(path).catch(() => null)
        if (info && Number(info.mtimeMs) > newest) {
          newest = Number(info.mtimeMs)
          candidate = path
        }
      }
    } catch { /* No conventional local logs folder. */ }
  }
  return candidate
}

export function createServiceLogFiles() {
  const selected = new Map<string, { owner: number; path: string }>()

  async function select(owner: number, path: string) {
    if (!localPath(path)) return null
    try {
      await regularFile(path)
      const canonical = await realpath(path)
      if (!localPath(canonical)) return null
      const id = randomUUID()
      if (selected.size >= MAX_SELECTIONS) selected.delete(selected.keys().next().value!)
      selected.set(id, { owner, path: canonical })
      return { id, name: basename(path) }
    } catch {
      return null
    }
  }

  async function read(owner: number, id: unknown): Promise<{ output: string; error?: string }> {
    const file = typeof id === 'string' ? selected.get(id) : undefined
    if (!file || file.owner !== owner) return { output: '', error: 'Choose the log file again.' }
    try {
      return { output: await readTail(file.path) }
    } catch {
      return { output: '', error: 'Could not read the selected log file.' }
    }
  }

  function release(owner: number, id: unknown) {
    if (typeof id === 'string' && selected.get(id)?.owner === owner) selected.delete(id)
  }
  return { select, read, release }
}
