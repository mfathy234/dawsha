import { lstat, mkdir, open, readdir, realpath, rename } from 'node:fs/promises'
import { isAbsolute, join, relative } from 'node:path'
import { entryNameError, moveError, nameOf, parentOf } from '../../shared/entryName'
import type { EntryKind, ExplorerCreateResult, ExplorerMoveResult } from '../../shared/explorerIpc'

const lower = (text: string): string => (process.platform === 'win32' || process.platform === 'darwin' ? text.toLowerCase() : text)

export class OpError extends Error {}

const missing = (error: unknown): boolean => (error as NodeJS.ErrnoException)?.code === 'ENOENT'

// A project relative path split into parts, refusing anything that could leave the checkout or touch Git metadata.
function partsOf(path: unknown): string[] {
  if (typeof path !== 'string' || path === '' || path.includes('\0') || path.includes('\\') || isAbsolute(path) || path.startsWith('/')) throw new OpError('Invalid path.')
  const parts = path.split('/')
  if (parts.some((part) => part === '' || part === '.' || part === '..' || part.toLowerCase() === '.git')) throw new OpError('Invalid path.')
  if (process.platform === 'win32' && parts.some((part) => part.includes(':'))) throw new OpError('Invalid path.')
  return parts
}

export async function checkoutRoot(folder: string): Promise<string> {
  const root = await realpath(folder)
  if (root.split(/[\\/]/).some((part) => part.toLowerCase() === '.git')) throw new OpError('Cannot change Git metadata.')
  return root
}

// Walks the existing components of a path, refusing a link at any of them. Returns how many components exist.
async function walkExisting(root: string, parts: readonly string[]): Promise<{ full: string; existing: number; lastIsDir: boolean }> {
  let full = root
  let existing = 0
  let lastIsDir = true
  for (const part of parts) {
    const next = join(full, part)
    let entry
    try {
      entry = await lstat(next)
    } catch (error) {
      if (missing(error)) break
      throw error
    }
    if (entry.isSymbolicLink()) throw new OpError('Cannot go through a symbolic link.')
    full = next
    existing += 1
    lastIsDir = entry.isDirectory()
    if (!lastIsDir && existing < parts.length) throw new OpError('A parent of that path is a file.')
  }
  return { full, existing, lastIsDir }
}

async function insideRoot(root: string, full: string): Promise<boolean> {
  const real = await realpath(full)
  const rel = relative(root, real)
  return rel !== '' && !rel.startsWith('..') && !isAbsolute(rel)
}

/** An existing entry of the checkout (not the root, no links on the way) as a full path. */
export async function existingEntry(folder: string, path: unknown): Promise<{ full: string; kind: EntryKind }> {
  const parts = partsOf(path)
  const root = await checkoutRoot(folder)
  const { full, existing, lastIsDir } = await walkExisting(root, parts)
  if (existing !== parts.length) throw new OpError(`${path} no longer exists.`)
  if (!(await insideRoot(root, full))) throw new OpError('That path is outside the project.')
  return { full, kind: lastIsDir ? 'folder' : 'file' }
}

/** Where a new entry would go: the parent must be a real folder of the checkout and the name must be free. */
async function freeSlot(folder: string, path: unknown, sameEntryAs?: string): Promise<string> {
  const parts = partsOf(path)
  const root = await checkoutRoot(folder)
  const parent = parts.slice(0, -1)
  const name = parts[parts.length - 1]
  const problem = entryNameError(name)
  if (problem) throw new OpError(problem)
  const walked = await walkExisting(root, parent)
  if (walked.existing !== parent.length || !walked.lastIsDir) throw new OpError('The folder does not exist.')
  const parentFull = parent.length === 0 ? root : walked.full
  if (parent.length > 0 && !(await insideRoot(root, parentFull))) throw new OpError('That path is outside the project.')
  const target = join(parentFull, name)
  let names: string[]
  try {
    names = await readdir(parentFull)
  } catch {
    throw new OpError('The folder cannot be read.')
  }
  const clash = names.find((entry) => lower(entry) === lower(name))
  if (clash !== undefined) {
    const caseOnly = sameEntryAs !== undefined && parentOf(sameEntryAs) === parts.slice(0, -1).join('/') && lower(nameOf(sameEntryAs)) === lower(name) && clash === nameOf(sameEntryAs)
    if (!caseOnly) throw new OpError(`${name} already exists here.`)
  }
  return target
}

export async function createEntry(folder: string, path: unknown, kind: unknown): Promise<ExplorerCreateResult> {
  try {
    if (kind !== 'file' && kind !== 'folder') throw new OpError('Invalid request.')
    const target = await freeSlot(folder, path)
    if (kind === 'folder') await mkdir(target)
    else await (await open(target, 'wx')).close()
    return { ok: true }
  } catch (error) {
    return { ok: false, error: describe(error, 'Could not create it.') }
  }
}

export async function moveEntry(folder: string, from: unknown, to: unknown): Promise<ExplorerMoveResult> {
  try {
    const source = await existingEntry(folder, from)
    partsOf(to)
    const refused = moveError({ from: from as string, to: to as string }, source.kind)
    if (refused) throw new OpError(refused)
    if (source.kind === 'folder' && lower(to as string).startsWith(`${lower(from as string)}/`)) throw new OpError('A folder cannot be moved into itself.')
    const target = await freeSlot(folder, to, from as string)
    await rename(source.full, target)
    return { ok: true }
  } catch (error) {
    return { ok: false, error: describe(error, 'Could not move it.') }
  }
}

function describe(error: unknown, fallback: string): string {
  if (error instanceof OpError) return error.message
  const code = (error as NodeJS.ErrnoException)?.code
  if (code === 'EPERM' || code === 'EACCES' || code === 'EBUSY') return 'It is in use or protected, so it cannot be changed now.'
  if (code === 'ENOENT') return 'It no longer exists.'
  return fallback
}
