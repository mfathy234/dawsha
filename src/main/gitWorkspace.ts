import { constants } from 'node:fs'
import { access, open, readdir, readFile, realpath, stat, writeFile } from 'node:fs/promises'
import { basename, dirname, join, relative } from 'node:path'
import {
  MAX_BASELINE_UNTRACKED,
  parseNumstatZ,
  sanitizeBaseline,
  validateRepoPaths,
  type GitDiffResult,
  type FileAgainstBaseResult,
  type GitFileEntry,
  type ProjectFileResult,
  type ProjectFileWriteResult,
  type ProjectFilesResult,
  type SessionBaseline,
  type SessionBaselineResult,
  type SessionStatusResult
} from '../shared/gitStatus'
import { asAddedDiff, git, hasHead, insideRoot, readTextFile, repoRoot, repoStatus } from './gitCommit'
import { editorConfig, saveWithRules } from './editorConfig'
import { decodeBytes, encodeText, unencodableChars } from './textEncoding'
import { DEFAULT_ENCODING, encodingLabel } from '../shared/textEncodings'
import { recordSave } from './localHistory/service'

const MAX_LISTED = 20_000
const MAX_WALKED = 5_000
export const MAX_READ_BYTES = 1024 * 1024
/** The biggest file the editor opens whole and saves; a bigger one opens as a read-only head. */
export const MAX_EDIT_BYTES = 5 * 1024 * 1024
const HEAD_BYTES = 2 * 1024 * 1024
const MAX_DIFF_CHARS = 200_000
const SKIPPED_DIRS = new Set(['.git', 'node_modules'])

const splitZ = (text: string): string[] => text.split('\0').filter((entry) => entry !== '')

async function walk(folder: string): Promise<{ files: string[]; truncated: boolean }> {
  const files: string[] = []
  const pending = ['']
  while (pending.length > 0) {
    const dir = pending.shift() as string
    let entries
    try {
      entries = await readdir(join(folder, dir), { withFileTypes: true })
    } catch {
      continue
    }
    for (const entry of entries) {
      const path = dir ? `${dir}/${entry.name}` : entry.name
      if (entry.isDirectory()) {
        if (!SKIPPED_DIRS.has(entry.name)) pending.push(path)
      } else if (entry.isFile()) {
        files.push(path)
        if (files.length >= MAX_WALKED) return { files, truncated: true }
      }
    }
  }
  return { files, truncated: false }
}

// Every file under the project, paths relative to the repository root (or the folder outside git).
// Files git ignores are left out so node_modules and build output do not swamp the list.
export async function projectFiles(folder: unknown): Promise<ProjectFilesResult> {
  if (typeof folder !== 'string' || folder === '') return { ok: false, error: 'No project folder.' }
  const root = await repoRoot(folder)
  if (!root) {
    const walked = await walk(folder)
    return { ok: true, files: walked.files.sort(), truncated: walked.truncated, repo: false, prefix: '' }
  }
  // Ask git for the folder's place in the repo: comparing paths breaks when one side went through a symlink
  // (macOS /var is /private/var) or a Windows short name.
  const prefix = await git(folder, ['rev-parse', '--show-prefix'])
  const scope = prefix.ok ? prefix.stdout.trim().replace(/\/$/, '') : ''
  const listed = await git(root, ['ls-files', '-z', '-c', '-o', '--exclude-standard', '--', scope || '.'])
  if (!listed.ok) return { ok: false, error: listed.message }
  const all = [...new Set(splitZ(listed.stdout))].sort()
  return { ok: true, files: all.slice(0, MAX_LISTED), truncated: all.length > MAX_LISTED, repo: true, prefix: scope }
}

export interface Missing {
  root: string
  realRoot: string
  scope: string
  rel: string
}

export type Resolved = { ok: true; root: string; rel: string; full: string; realRel: string } | { ok: false; error: string; missing?: Missing }

const lower = (text: string): string => (process.platform === 'win32' ? text.toLowerCase() : text)

// A project can be a sub folder of its repository: paths are repo-relative, but only those under the project's own prefix are the project's.
const inScope = (scope: string, rel: string): boolean => scope === '' || lower(rel).startsWith(`${lower(scope)}/`)

// The real path of a project file for other main-side features (opening it in an editor), or null when it is not one.
export async function resolveProjectPath(folder: unknown, path: unknown): Promise<string | null> {
  const target = await resolveProjectFile(folder, path)
  return target.ok ? target.full : null
}

// The one validator for a project file: relative path checks, then the real location (symlinks resolved)
// must still be inside the project's real root. realRel is that location relative to the real root, in its
// on-disk casing, for git.
export async function resolveProjectFile(folder: unknown, path: unknown): Promise<Resolved> {
  if (typeof folder !== 'string' || folder === '') return { ok: false, error: 'No project folder.' }
  const checked = validateRepoPaths([path])
  if (!checked.ok) return { ok: false, error: checked.error }
  const rel = checked.paths[0]
  if (process.platform === 'win32' && rel.includes(':')) return { ok: false, error: `Invalid file path: ${rel}` }
  const root = (await repoRoot(folder)) ?? folder
  const lexical = insideRoot(root, rel)
  if (!lexical) return { ok: false, error: `Path is outside the project: ${rel}` }
  let realRoot: string
  let scope: string
  try {
    realRoot = await realpath(root)
    scope = relative(realRoot, await realpath(folder)).replace(/\\/g, '/')
  } catch {
    return { ok: false, error: 'No project folder.' }
  }
  if (scope.startsWith('..')) scope = ''
  if (!inScope(scope, rel)) return { ok: false, error: `Path is outside the project: ${rel}` }
  try {
    const full = await realpath(lexical)
    const realRel = relative(realRoot, full).replace(/\\/g, '/')
    if (!insideRoot(realRoot, full) || !inScope(scope, realRel)) return { ok: false, error: `Path is outside the project: ${rel}` }
    return { ok: true, root, rel, full, realRel }
  } catch {
    return { ok: false, error: `${rel} no longer exists.`, missing: { root, realRoot, scope, rel } }
  }
}

async function readResolved(target: Extract<Resolved, { ok: true }>, encoding: string = DEFAULT_ENCODING): Promise<ProjectFileResult> {
  let size: number
  let mtimeMs: number
  try {
    const info = await stat(target.full)
    if (!info.isFile()) return { ok: false, error: `${target.rel} is not a file.` }
    size = info.size
    mtimeMs = info.mtimeMs
  } catch {
    return { ok: false, error: `${target.rel} no longer exists.` }
  }
  if (size > MAX_EDIT_BYTES) return { ok: true, text: null, size, reason: 'large', mtimeMs }
  let bytes: Buffer
  try {
    bytes = await readFile(target.full)
  } catch {
    return { ok: false, error: `${target.rel} no longer exists.` }
  }
  const decoded = await decodeBytes(bytes, encoding)
  if (!decoded.ok) return { ok: true, text: null, size, reason: decoded.reason, mtimeMs }
  const writable = await access(target.full, constants.W_OK).then(() => true, () => false)
  return { ok: true, text: decoded.text, size, mtimeMs, ...(writable ? {} : { readOnly: true }) }
}

// One project file as text, refusing paths outside the project, binary files and very large files.
export async function readProjectFile(folder: unknown, path: unknown, encoding: string = DEFAULT_ENCODING): Promise<ProjectFileResult> {
  const target = await resolveProjectFile(folder, path)
  return target.ok ? readResolved(target, encoding) : target
}

/** The first part of a file too big to open whole, as text to read. */
export async function readProjectHead(folder: unknown, path: unknown, encoding: string = DEFAULT_ENCODING): Promise<ProjectFileResult> {
  const target = await resolveProjectFile(folder, path)
  if (!target.ok) return target
  let handle
  try {
    handle = await open(target.full, 'r')
    const info = await handle.stat()
    if (!info.isFile()) return { ok: false, error: `${target.rel} is not a file.` }
    const buffer = Buffer.alloc(Math.min(info.size, HEAD_BYTES))
    const { bytesRead } = await handle.read(buffer, 0, buffer.length, 0)
    const head = buffer.subarray(0, bytesRead)
    if (head.includes(0) && !encoding.startsWith('utf16')) return { ok: true, text: null, size: info.size, reason: 'binary', mtimeMs: info.mtimeMs }
    const lastBreak = head.lastIndexOf(0x0a)
    const whole = lastBreak > 0 ? head.subarray(0, lastBreak + 1) : head
    const decoded = encoding === DEFAULT_ENCODING ? { ok: true as const, text: new TextDecoder('utf-8').decode(whole) } : await decodeBytes(whole, encoding)
    if (!decoded.ok) return { ok: true, text: null, size: info.size, reason: decoded.reason, mtimeMs: info.mtimeMs }
    return { ok: true, text: decoded.text, size: info.size, mtimeMs: info.mtimeMs, readOnly: true, truncated: true }
  } catch (error) {
    return { ok: false, error: `Could not read ${target.rel}: ${(error as Error).message}` }
  } finally {
    await handle?.close().catch(() => undefined)
  }
}

// Previewed edits must preserve their exact text and refuse a changed or missing original.
export interface ProjectFileWriteOptions { literal: true; expectedText: string }

async function writeAll(handle: Awaited<ReturnType<typeof open>>, bytes: Buffer): Promise<void> {
  let offset = 0
  while (offset < bytes.length) {
    const { bytesWritten } = await handle.write(bytes, offset, bytes.length - offset, offset)
    if (bytesWritten <= 0) throw new Error('The filesystem stopped accepting file data.')
    offset += bytesWritten
  }
}

// Saves an existing text file through one open handle, so the checks and the write see the same file.
// A changed mtime means someone else wrote it since it was read.
export async function writeProjectFile(folder: unknown, path: unknown, text: unknown, expectedMtime: unknown, options?: ProjectFileWriteOptions, encoding: string = DEFAULT_ENCODING, sourceEncoding: string = encoding): Promise<ProjectFileWriteResult> {
  if (typeof text !== 'string' || typeof expectedMtime !== 'number' || !Number.isFinite(expectedMtime)) return { ok: false, error: 'Invalid save request.' }
  if (Buffer.byteLength(text, 'utf8') > MAX_EDIT_BYTES) return { ok: false, error: 'File is too large to save here.' }
  const target = await resolveProjectFile(folder, path)
  if (!target.ok) return target.missing && !options?.literal ? createProjectFile(target.missing, text) : target
  let handle
  try {
    handle = await open(target.full, 'r+')
  } catch (error) {
    return { ok: false, error: `Could not open ${target.rel}: ${(error as Error).message}` }
  }
  try {
    const info = await handle.stat()
    if (!info.isFile()) return { ok: false, error: `${target.rel} is not a file.` }
    if (info.size > MAX_EDIT_BYTES) return { ok: false, error: `${target.rel} is too large to edit here.` }
    const bytes = await handle.readFile()
    const decoded = await decodeBytes(bytes, sourceEncoding)
    if (!decoded.ok) return { ok: false, error: decoded.reason === 'binary' ? `${target.rel} is a binary file.` : `${target.rel} is not UTF-8, so it cannot be saved here. Open it in VS Code.` }
    if (info.mtimeMs !== expectedMtime || (options?.literal && decoded.text !== options.expectedText)) return { ok: false, conflict: true, error: `${target.rel} changed on disk.` }
    const out = options?.literal ? text : saveWithRules(text, decoded.text, await editorConfig(folder as string, path))
    const lost = await unencodableChars(out, encoding)
    if (lost.length) return { ok: false, error: `${target.rel} was not saved: ${lost.slice(0, 8).join(' ')}${lost.length > 8 ? ' and more' : ''} cannot be written in ${encodingLabel(encoding)}. The file on disk is unchanged.` }
    const encoded = await encodeText(out, encoding)
    try {
      await handle.truncate(0)
      await writeAll(handle, encoded)
      await handle.sync()
      recordSave(folder as string, target.rel, out)
      return { ok: true, mtimeMs: (await handle.stat()).mtimeMs }
    } catch (error) {
      if (!options?.literal) throw error
      try {
        await handle.truncate(0)
        await writeAll(handle, bytes)
        await handle.sync()
      } catch (rollbackError) {
        return { ok: false, error: `Could not save ${target.rel}: ${(error as Error).message}. Rollback failed: ${(rollbackError as Error).message}` }
      }
      return { ok: false, error: `Could not save ${target.rel}: ${(error as Error).message}. Original contents restored.` }
    }
  } catch (error) {
    return { ok: false, error: `Could not save ${target.rel}: ${(error as Error).message}` }
  } finally {
    await handle.close().catch(() => undefined)
  }
}

// Saving a file that was deleted on disk while it was open writes it again, as long as its folder is still inside the project.
async function createProjectFile(missing: Missing, text: string): Promise<ProjectFileWriteResult> {
  const lexical = insideRoot(missing.root, missing.rel)
  if (!lexical) return { ok: false, error: `Path is outside the project: ${missing.rel}` }
  try {
    const parent = await realpath(dirname(lexical))
    const full = join(parent, basename(lexical))
    const realRel = relative(missing.realRoot, full).replace(/\\/g, '/')
    if (realRel.startsWith('..') || !inScope(missing.scope, realRel)) return { ok: false, error: `Path is outside the project: ${missing.rel}` }
    const rules = await editorConfig(missing.scope ? join(missing.realRoot, missing.scope) : missing.realRoot, missing.rel)
    await writeFile(full, saveWithRules(text, '', rules), { encoding: 'utf8', flag: 'wx' })
    return { ok: true, mtimeMs: (await stat(full)).mtimeMs }
  } catch (error) {
    return { ok: false, error: `Could not save ${missing.rel}: ${(error as Error).message}` }
  }
}

const MERGE_BASE_TTL_MS = 5000
const mergeBases = new Map<string, { at: number; base: Promise<string | null> }>()

// The merge base is the same for every file of a root, so a burst of watcher refreshes asks git once.
export function mergeBase(root: string): Promise<string | null> {
  const hit = mergeBases.get(root)
  if (hit && Date.now() - hit.at < MERGE_BASE_TTL_MS) return hit.base
  const base = findMergeBase(root)
  mergeBases.set(root, { at: Date.now(), base })
  return base
}

async function findMergeBase(root: string): Promise<string | null> {
  if (!(await hasHead(root))) return null
  for (const ref of ['origin/main', 'main', 'master']) {
    if (!(await git(root, ['rev-parse', '--verify', '-q', `${ref}^{commit}`])).ok) continue
    const base = await git(root, ['merge-base', 'HEAD', ref])
    if (base.ok && base.stdout.trim()) return base.stdout.trim()
  }
  return 'HEAD'
}

// The file's text at the merge base with main (null for a file that is new on this branch) next to the working copy.
// A base over the size cap comes back as null with reason 'large'.
export async function fileAgainstBase(folder: unknown, path: unknown): Promise<FileAgainstBaseResult> {
  const target = await resolveProjectFile(folder, path)
  if (!target.ok) return target.missing ? deletedAgainstBase(target.missing, target.error) : target
  const current = await readResolved(target)
  if (!current.ok) return current
  if (current.text === null) return { ok: false, error: current.reason === 'large' ? 'File is too large to compare.' : current.reason === 'encoding' ? 'File is not UTF-8.' : 'File is binary.' }
  const root = await repoRoot(folder)
  const base = root ? await mergeBase(root) : null
  if (!root) return { ok: true, base: null, text: current.text, reason: 'norepo' }
  if (!base) return { ok: true, base: null, text: current.text }
  const shown = await git(root, ['show', `${base}:${target.realRel}`])
  if ((shown.ok && Buffer.byteLength(shown.stdout, 'utf8') > MAX_READ_BYTES) || (!shown.ok && /maxBuffer/i.test(shown.message))) return { ok: true, base: null, text: current.text, reason: 'large' }
  return { ok: true, base: shown.ok ? shown.stdout : null, text: current.text }
}

// A file that is gone from the working tree: its merge-base text next to an empty file, so Files can show what was deleted.
async function deletedAgainstBase(missing: { root: string; rel: string }, error: string): Promise<FileAgainstBaseResult> {
  const base = await mergeBase(missing.root)
  const shown = base ? await git(missing.root, ['show', `${base}:${missing.rel}`]) : null
  if (!shown?.ok || Buffer.byteLength(shown.stdout, 'utf8') > MAX_READ_BYTES) return { ok: false, error }
  return { ok: true, base: shown.stdout, text: '', deleted: true }
}

// Records the repo state when a session starts, without touching the working tree or the stash list.
export async function sessionBaseline(folder: unknown): Promise<SessionBaselineResult> {
  const root = await repoRoot(folder)
  if (!root) return { ok: false, error: 'This folder is not a git repository.' }
  const at = Date.now()
  const stash = await git(root, ['stash', 'create'])
  let ref = stash.ok ? stash.stdout.trim() || null : null
  if (!ref && (await hasHead(root))) {
    const head = await git(root, ['rev-parse', 'HEAD'])
    ref = head.ok ? head.stdout.trim() || null : null
  }
  const others = await git(root, ['ls-files', '-z', '-o', '--exclude-standard'])
  const untracked = others.ok ? splitZ(others.stdout).slice(0, MAX_BASELINE_UNTRACKED) : []
  return { ok: true, baseline: { ref, at, untracked } }
}

async function commitExists(root: string, ref: string | null): Promise<boolean> {
  return ref !== null && (await git(root, ['cat-file', '-e', `${ref}^{commit}`])).ok
}

async function untrackedSince(root: string, file: GitFileEntry, baseline: SessionBaseline, known: Set<string>): Promise<boolean> {
  if (!known.has(file.path)) return true
  try {
    return (await stat(join(root, file.path))).mtimeMs > baseline.at
  } catch {
    return false
  }
}

// The uncommitted files this session changed: tracked files that differ from the baseline, and
// untracked files that are new or were edited since it started. Counts are against the baseline.
// When the baseline commit is gone (git gc on a very old session), it falls back to all changes.
export async function sessionStatus(folder: unknown, rawBaseline: unknown): Promise<SessionStatusResult> {
  const current = await repoStatus(folder)
  if (!current.ok) return current
  const baseline = sanitizeBaseline(rawBaseline)
  if (!baseline) return { ok: false, error: 'This session has no starting point recorded.' }
  const root = current.status.root
  if (!(await commitExists(root, baseline.ref))) return { ok: true, status: current.status, since: baseline.at, fellBack: true }
  const numstat = await git(root, ['diff', baseline.ref as string, '--numstat', '-z', '-M'])
  const counts = new Map(parseNumstatZ(numstat.ok ? numstat.stdout : '').map((entry) => [entry.path, entry]))
  const known = new Set(baseline.untracked)
  const files: GitFileEntry[] = []
  for (const file of current.status.files) {
    if (file.untracked) {
      if (await untrackedSince(root, file, baseline, known)) files.push(file)
      continue
    }
    const count = counts.get(file.path)
    if (count) files.push({ ...file, added: count.added, removed: count.removed })
  }
  return { ok: true, status: { ...current.status, files }, since: baseline.at, fellBack: false }
}

// A file's diff against the session's starting point instead of the last commit.
export async function fileDiffSince(folder: unknown, path: unknown, rawBaseline: unknown): Promise<GitDiffResult> {
  const checked = validateRepoPaths([path])
  if (!checked.ok) return { ok: false, error: checked.error }
  const baseline = sanitizeBaseline(rawBaseline)
  const current = await repoStatus(folder)
  if (!current.ok) return { ok: false, error: current.error }
  const root = current.status.root
  const entry = current.status.files.find((file) => file.path === checked.paths[0])
  if (!entry) {
    // Nothing uncommitted: what changed since the start was committed (or deleted and committed). The working
    // tree equals HEAD for this path, so diffing the starting commit against it shows that, and is empty when
    // the file is back as it was or never reached git.
    if (!baseline || !(await commitExists(root, baseline.ref))) return { ok: true, text: '' }
    const diff = await git(root, ['diff', baseline.ref as string, '--no-color', '--', checked.paths[0]])
    if (!diff.ok) return { ok: false, error: diff.message }
    return { ok: true, text: diff.stdout.length > MAX_DIFF_CHARS ? diff.stdout.slice(0, MAX_DIFF_CHARS) : diff.stdout }
  }
  if (entry.untracked) {
    const text = await readTextFile(join(root, entry.path))
    return { ok: true, text: text === null ? '' : asAddedDiff(entry.path, text) }
  }
  const ref = baseline && (await commitExists(root, baseline.ref)) ? (baseline.ref as string) : (await hasHead(root)) ? 'HEAD' : null
  const args = ref ? ['diff', ref] : ['diff', '--cached']
  const paths = entry.origPath ? [entry.origPath, entry.path] : [entry.path]
  const diff = await git(root, [...args, '--no-color', '-M', '--', ...paths])
  if (!diff.ok) return { ok: false, error: diff.message }
  return { ok: true, text: diff.stdout.length > MAX_DIFF_CHARS ? diff.stdout.slice(0, MAX_DIFF_CHARS) : diff.stdout }
}
