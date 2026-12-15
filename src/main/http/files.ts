import { lstat, mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { dirname, join, resolve, sep } from 'node:path'
import { createHash, randomUUID } from 'node:crypto'

export function slug(name: string, id: string): string {
  const label = name.normalize('NFKD').replace(/[^a-zA-Z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').toLowerCase().slice(0, 60) || 'item'
  return `${label}-${createHash('sha256').update(id).digest('hex').slice(0, 10)}`
}

/**
 * Refuses a symbolic link at `path` or at any folder between it and `boundary`, both included.
 * Folders above the boundary belong to the person (a linked project or home folder, /var on macOS) and are not checked.
 * Without a boundary only `path` itself is checked.
 */
export async function assertSafePath(path: string, boundary?: string): Promise<void> {
  const full = resolve(path)
  const stop = boundary ? resolve(boundary) : full
  if (full !== stop && within(stop, full)) await assertSafePath(dirname(full), stop)
  try { if ((await lstat(full)).isSymbolicLink()) throw new Error('HTTP workspace cannot contain symbolic links') }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error }
}

export function within(root: string, path: string): boolean {
  return resolve(path).startsWith(`${resolve(root)}${sep}`)
}

const writing = new Map<string, Promise<void>>()
const RENAME_BUSY = new Set(['EPERM', 'EACCES', 'EBUSY'])
const RENAME_TRIES = 5

/** Writes to one file run one after another: on Windows two renames onto the same file at once fail with EPERM. */
export function atomicJson(path: string, value: unknown, boundary?: string): Promise<void> {
  const key = resolve(path)
  const next = (writing.get(key) ?? Promise.resolve()).catch(() => undefined).then(() => writeAtomic(path, value, boundary))
  writing.set(key, next)
  void next.finally(() => { if (writing.get(key) === next) writing.delete(key) }).catch(() => undefined)
  return next
}

async function writeAtomic(path: string, value: unknown, boundary?: string): Promise<void> {
  await assertSafePath(path, boundary)
  await mkdir(dirname(path), { recursive: true })
  const temporary = join(dirname(path), `.${randomUUID()}.tmp`)
  try {
    await writeFile(temporary, `${JSON.stringify(value, null, 2)}\n`, { flag: 'wx', mode: 0o600 })
    await renameWithRetry(temporary, path)
  } finally { await rm(temporary, { force: true }) }
}

/** A scanner or indexer can hold the target open for a moment on Windows; try again briefly before failing. */
async function renameWithRetry(from: string, to: string): Promise<void> {
  for (let attempt = 1; ; attempt++) {
    try { await rename(from, to); return }
    catch (error) {
      const code = (error as NodeJS.ErrnoException).code ?? ''
      if (process.platform !== 'win32' || !RENAME_BUSY.has(code) || attempt >= RENAME_TRIES) throw error
      await new Promise(done => setTimeout(done, 20 * attempt))
    }
  }
}

export async function readJson<T>(path: string, fallback: T, boundary?: string): Promise<T> {
  await assertSafePath(path, boundary)
  try { return JSON.parse(await readFile(path, 'utf8')) as T }
  catch (error) { if ((error as NodeJS.ErrnoException).code === 'ENOENT') return fallback; throw error }
}
