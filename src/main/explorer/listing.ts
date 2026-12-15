import { readdir } from 'node:fs/promises'
import { join } from 'node:path'
import { IGNORED_MAX, LIST_MAX_BYTES, PROBE_MAX_PATHS, type ExplorerListResult, type ExplorerProbeResult, type ProbeEntry } from '../../shared/explorerIpc'
import { git, repoRoot } from '../gitCommit'
import { projectFiles } from '../gitWorkspace'
import { existingEntry, OpError } from './fileOps'

const SKIPPED = new Set(['.git', 'node_modules', 'dist', 'build', 'out', 'target', 'bin', 'obj', '.next', '.nuxt', 'coverage', '__pycache__', '.venv', 'venv', '.gradle', '.idea', '.cache'])
const CHECK_CHUNK = 120
const WALK_BUDGET = 50_000

const splitZ = (text: string): string[] => text.split('\0').filter((entry) => entry !== '')
const skipped = (path: string): boolean => path.split('/').some((part) => SKIPPED.has(part))

/** Keeps the paths that fit in the IPC budget; returns how many were left out. */
export function capPaths(paths: readonly string[], maxBytes = LIST_MAX_BYTES): { kept: string[]; dropped: number } {
  let bytes = 0
  for (let at = 0; at < paths.length; at += 1) {
    bytes += paths[at].length * 2 + 8
    if (bytes > maxBytes) return { kept: paths.slice(0, at), dropped: paths.length - at }
  }
  return { kept: [...paths], dropped: 0 }
}

async function walkIgnored(folder: string, dir: string, out: string[], limit: number): Promise<number> {
  const pending = [dir]
  let seen = 0
  while (pending.length > 0) {
    const current = pending.shift() as string
    let entries
    try {
      entries = await readdir(join(folder, current), { withFileTypes: true })
    } catch {
      continue
    }
    for (const entry of entries) {
      const path = `${current}/${entry.name}`
      if (entry.isDirectory()) {
        if (!SKIPPED.has(entry.name)) pending.push(path)
      } else if (entry.isFile()) {
        seen += 1
        if (out.length < limit) out.push(path)
        if (seen >= WALK_BUDGET) return seen
      }
    }
  }
  return seen
}

// The git-ignored files under the project, from git's own list; folders git collapses are walked here with limits.
async function ignoredFiles(root: string, scope: string): Promise<{ files: string[]; more: number }> {
  const listed = await git(root, ['ls-files', '-z', '-o', '-i', '--exclude-standard', '--directory', '--', scope || '.'])
  if (!listed.ok) return { files: [], more: 0 }
  const files: string[] = []
  let total = 0
  for (const entry of splitZ(listed.stdout)) {
    if (entry.endsWith('/')) {
      const dir = entry.slice(0, -1)
      if (!skipped(dir)) total += await walkIgnored(root, dir, files, IGNORED_MAX)
    } else if (!skipped(entry)) {
      total += 1
      if (files.length < IGNORED_MAX) files.push(entry)
    }
  }
  return { files, more: total - files.length }
}

export async function listProject(folder: string, showIgnored: boolean): Promise<ExplorerListResult> {
  const base = await projectFiles(folder)
  if (!base.ok) return base
  const capped = capPaths(base.files)
  let ignored: string[] = []
  let ignoredMore = 0
  if (showIgnored && base.repo) {
    const root = await repoRoot(folder)
    if (root) {
      const found = await ignoredFiles(root, base.prefix)
      const own = new Set(base.files)
      ignored = found.files.filter((path) => !own.has(path)).sort()
      ignoredMore = found.more
    }
  }
  const room = capPaths(ignored, Math.max(0, LIST_MAX_BYTES - capped.kept.reduce((sum, path) => sum + path.length * 2 + 8, 0)))
  return { ok: true, files: capped.kept, truncated: base.truncated || capped.dropped > 0, repo: base.repo, prefix: base.prefix, ignored: room.kept, ignoredMore: ignoredMore + room.dropped }
}

async function ignoredSet(folder: string, paths: readonly string[]): Promise<Set<string>> {
  const result = new Set<string>()
  for (let at = 0; at < paths.length; at += CHECK_CHUNK) {
    const chunk = paths.slice(at, at + CHECK_CHUNK)
    const out = await git(folder, ['check-ignore', '--', ...chunk], undefined, false)
    for (const line of out.stdout.split('\n')) if (line !== '' && !line.startsWith('"')) result.add(line.replace(/\r$/, ''))
  }
  return result
}

/** What each project-relative path is on disk now; used to patch the tree after a watcher batch. */
export async function probePaths(folder: string, paths: unknown): Promise<ExplorerProbeResult> {
  if (!Array.isArray(paths) || paths.length > PROBE_MAX_PATHS || paths.some((path) => typeof path !== 'string')) return { ok: false, error: 'Invalid request.' }
  const found: ProbeEntry[] = []
  for (const path of paths as string[]) {
    try {
      const info = await existingEntry(folder, path)
      found.push({ path, kind: info.kind, ignored: false })
    } catch (error) {
      if (!(error instanceof OpError)) found.push({ path, kind: null, ignored: false })
      else if (/no longer exists/.test(error.message)) found.push({ path, kind: null, ignored: false })
    }
  }
  const present = found.filter((entry) => entry.kind !== null).map((entry) => entry.path)
  if (present.length > 0 && (await repoRoot(folder))) {
    const hidden = await ignoredSet(folder, present)
    for (const entry of found) entry.ignored = hidden.has(entry.path)
  }
  return { ok: true, entries: found }
}
