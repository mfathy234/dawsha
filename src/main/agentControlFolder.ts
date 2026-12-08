import { statSync } from 'node:fs'
import { resolve } from 'node:path'
import { canonicalPathSync } from './canonicalPath'
import { containsProjectPath } from './projectContainment'

export type FolderCheck = { ok: true; cwd: string } | { ok: false; message: string }

const isFolder = (path: string): boolean => {
  try {
    return statSync(path).isDirectory()
  } catch {
    return false
  }
}

/**
 * The folder a started agent works in. It must exist and sit inside a known project folder or the folder the caller
 * itself works in, so an agent cannot point a new agent at the rest of the disk.
 */
export function checkStartFolder(requested: string | undefined, fromCwd: string, callerCwd: string, projectFolders: readonly string[]): FolderCheck {
  if (requested === undefined) return isFolder(callerCwd) ? { ok: true, cwd: callerCwd } : { ok: false, message: `The folder ${callerCwd} no longer exists.` }
  const path = resolve(fromCwd, requested)
  if (!isFolder(path)) return { ok: false, message: `${requested} is not an existing folder.` }
  const real = canonicalPathSync(path)
  const roots = [callerCwd, ...projectFolders].map((root) => canonicalPathSync(root))
  if (!roots.some((root) => containsProjectPath(root, real))) return { ok: false, message: `${requested} is outside your folder and every project folder in Dawsha.` }
  return { ok: true, cwd: path }
}
