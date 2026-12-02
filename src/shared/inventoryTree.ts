/**
 * The files a session touched, as a folder tree relative to the session's folder. Files in the agent's own
 * session scratchpad sit under one "Session scratchpad" folder, and other files outside the project under one
 * "Outside this project" folder. Chains of single folders fold into one row ("src/renderer/inventory"),
 * so a narrow panel stays readable.
 */
import type { FileTouch } from './chatInventory'
import { buildTree, type TreeNode } from './fileTree'

export type TouchFilter = 'all' | 'changed' | 'read'

export interface TouchNode {
  /** The row label: a file name, a folded folder chain, or the outside group. */
  name: string
  /** Unique within the tree, for keys and fold state. */
  path: string
  kind: 'folder' | 'file'
  /** The file's touch; null for a folder. */
  touch: FileTouch | null
  /** Files under a folder (1 for a file). */
  files: number
  /** Files under a folder the session edited or created. */
  changed: number
  children: TouchNode[]
}

export const OUTSIDE_PATH = '\u0000outside'
export const OUTSIDE_LABEL = 'Outside this project'
export const SCRATCH_PATH = '\u0000scratchpad'
export const SCRATCH_LABEL = 'Session scratchpad'
/** Claude Code's per-session scratchpad: <temp>/claude/<hash>/<session id>/scratchpad/... Files there are shown by their path inside it. */
const SCRATCHPAD = /[\\/][0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}[\\/]scratchpad[\\/](.+)$/i

const slashes = (path: string): string => path.replace(/\\/g, '/')
const trimEnd = (path: string): string => path.replace(/\/+$/, '')
const isAbsolute = (path: string): boolean => /^(?:[A-Za-z]:\/|\/)/.test(path)
/** Windows paths compare without case; others with it. */
const sameStart = (path: string, prefix: string): boolean =>
  /^[A-Za-z]:\//.test(prefix) ? path.toLowerCase().startsWith(prefix.toLowerCase()) : path.startsWith(prefix)

/** The path relative to the folder, or null when it is outside. A relative path is already relative to it. */
export function relativeTo(folder: string, path: string): string | null {
  const file = slashes(path)
  if (!isAbsolute(file)) return file.replace(/^\.\//, '')
  const root = trimEnd(slashes(folder))
  if (root === '' || !sameStart(file, `${root}/`)) return null
  return file.slice(root.length + 1)
}

/**
 * A file's path inside a git repository, as git status lists it, or null when it is outside the repository.
 * An absolute path is taken as is; a relative one is relative to the session folder, which may be a sub-folder.
 * The folder is always inside its repository, so when the two are spelled differently (a short Windows name, a
 * symlink) the folder is taken as the root.
 */
export function repoPath(root: string, folder: string, path: string): string | null {
  const file = slashes(path).replace(/^\.\//, '')
  const base = trimEnd(slashes(root))
  const dir = trimEnd(slashes(folder))
  const sub = base !== '' && sameStart(`${dir}/`, `${base}/`) ? dir.slice(base.length + 1) : ''
  const join = (inFolder: string): string => (sub === '' ? inFolder : `${sub}/${inFolder}`)
  if (!isAbsolute(file)) return join(file)
  const inRoot = relativeTo(base, file)
  if (inRoot) return inRoot
  const inFolder = relativeTo(dir, file)
  return inFolder ? join(inFolder) : null
}

/** An outside path shown short: ~ for the home folder. */
export function shortOutside(path: string, home: string): string {
  const file = slashes(path)
  const base = trimEnd(slashes(home))
  return base !== '' && sameStart(file, `${base}/`) ? `~${file.slice(base.length)}` : file
}

const keeps = (touch: FileTouch, filter: TouchFilter): boolean =>
  filter === 'all' || (filter === 'changed' ? touch.edits > 0 : touch.edits === 0)

function decorate(node: TreeNode, touches: Map<string, FileTouch>, prefix: string): TouchNode {
  const children = node.children.map((child) => decorate(child, touches, prefix))
  const touch = node.kind === 'file' ? touches.get(node.path) ?? null : null
  return {
    name: node.name,
    path: `${prefix}${node.path}`,
    kind: node.kind,
    touch,
    files: node.kind === 'file' ? 1 : children.reduce((sum, child) => sum + child.files, 0),
    changed: node.changed,
    children
  }
}

/** A folder whose only child is a folder becomes one row named for both. */
function fold(node: TouchNode): TouchNode {
  if (node.kind === 'file') return node
  let current = node
  while (current.children.length === 1 && current.children[0].kind === 'folder') {
    const only = current.children[0]
    current = { ...only, name: `${current.name}/${only.name}` }
  }
  return { ...current, children: current.children.map(fold) }
}

function subtree(entries: { key: string; touch: FileTouch }[], prefix: string): TouchNode[] {
  const touches = new Map(entries.map((entry) => [entry.key, entry.touch]))
  const status = new Map(entries.filter((entry) => entry.touch.edits > 0).map((entry) => [entry.key, entry.touch.created ? 'A' : 'M']))
  return buildTree(entries.map((entry) => entry.key), status).map((node) => fold(decorate(node, touches, prefix)))
}

/** The touched files as a tree: the session folder's files first, then one folder for files outside it. */
export function buildTouchTree(files: readonly FileTouch[], folder: string, filter: TouchFilter = 'all', home = ''): TouchNode[] {
  const inside: { key: string; touch: FileTouch }[] = []
  const outside: { key: string; touch: FileTouch }[] = []
  const scratch: { key: string; touch: FileTouch }[] = []
  for (const touch of files) {
    if (!keeps(touch, filter)) continue
    const relative = relativeTo(folder, touch.path)
    const scratchpad = SCRATCHPAD.exec(touch.path)
    if (relative !== null && relative !== '') inside.push({ key: relative, touch })
    else if (scratchpad) scratch.push({ key: slashes(scratchpad[1]), touch })
    else outside.push({ key: shortOutside(touch.path, home).replace(/^\/+/, ''), touch })
  }
  return [...subtree(inside, ''), ...group(scratch, SCRATCH_PATH, SCRATCH_LABEL), ...group(outside, OUTSIDE_PATH, OUTSIDE_LABEL)]
}

/** One folder row holding a set of files, or nothing when the set is empty. */
function group(entries: { key: string; touch: FileTouch }[], path: string, name: string): TouchNode[] {
  if (entries.length === 0) return []
  const children = subtree(entries, `${path}/`)
  return [{
    name,
    path,
    kind: 'folder',
    touch: null,
    files: children.reduce((sum, child) => sum + child.files, 0),
    changed: children.reduce((sum, child) => sum + child.changed, 0),
    children
  }]
}

/** How many of the files a filter keeps, for the filter chips. */
export function touchCounts(files: readonly FileTouch[]): Record<TouchFilter, number> {
  const changed = files.filter((file) => file.edits > 0).length
  return { all: files.length, changed, read: files.length - changed }
}
