import type { StatusLetter } from '../../shared/fileTree'

export type EntryKind = 'file' | 'folder'

export interface TreeEntry {
  name: string
  path: string
  kind: EntryKind
  parent: string
  status: StatusLetter | null
  ignored: boolean
}

/** One visible row. `index` and `size` are the place among its siblings, for the tree's accessibility attributes. */
export interface ModelRow {
  node: TreeEntry
  depth: number
  index: number
  size: number
}

export interface PatchChange {
  path: string
  kind: EntryKind | null
  ignored?: boolean
}

const compareEntries = (a: TreeEntry, b: TreeEntry): number => {
  if (a.kind !== b.kind) return a.kind === 'folder' ? -1 : 1
  const left = a.name.toLowerCase()
  const right = b.name.toLowerCase()
  if (left !== right) return left < right ? -1 : 1
  return a.name < b.name ? -1 : a.name > b.name ? 1 : 0
}

const parentPath = (path: string): string => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '')
const baseName = (path: string): string => path.slice(path.lastIndexOf('/') + 1)

/** The project's entries as a sorted tree that can be patched in place. Rows are listed only for open folders. */
export class TreeModel {
  private readonly entries = new Map<string, TreeEntry>()
  private readonly kids = new Map<string, string[]>([['', []]])
  private counts = new Map<string, number>()
  private status = new Map<string, StatusLetter>()
  /** Bumped on every change, so a view can tell when its row list is stale. */
  version = 0

  get size(): number {
    return this.entries.size
  }

  get(path: string): TreeEntry | undefined {
    return this.entries.get(path)
  }

  has(path: string): boolean {
    return this.entries.has(path)
  }

  childrenOf(folder: string): string[] {
    return this.kids.get(folder) ?? []
  }

  changedIn(folder: string): number {
    return this.counts.get(folder) ?? 0
  }

  /** Every folder path of the tree. */
  folders(): string[] {
    const out: string[] = []
    for (const entry of this.entries.values()) if (entry.kind === 'folder') out.push(entry.path)
    return out
  }

  /** Replaces everything: `files` and `ignored` are file paths, `folders` are folders that may hold no files. */
  load(files: readonly string[], status: ReadonlyMap<string, StatusLetter>, ignored: readonly string[] = [], folders: readonly string[] = []): void {
    this.entries.clear()
    this.kids.clear()
    this.kids.set('', [])
    this.status = new Map(status)
    for (const path of files) this.insertRaw(path, 'file', false)
    for (const path of ignored) this.insertRaw(path, 'file', true)
    for (const path of status.keys()) this.insertRaw(path, 'file', false)
    for (const path of folders) this.insertRaw(path, 'folder', false)
    for (const list of this.kids.values()) list.sort((a, b) => compareEntries(this.entries.get(a) as TreeEntry, this.entries.get(b) as TreeEntry))
    this.recount()
    this.version += 1
  }

  private ensureFolder(path: string): void {
    if (path === '' || this.entries.has(path)) return
    const parent = parentPath(path)
    this.ensureFolder(parent)
    this.entries.set(path, { name: baseName(path), path, kind: 'folder', parent, status: null, ignored: false })
    this.kids.set(path, [])
    this.kids.get(parent)?.push(path)
  }

  private insertRaw(path: string, kind: EntryKind, ignored: boolean): boolean {
    const clean = path.replace(/\\/g, '/').replace(/\/+$/, '')
    if (clean === '' || this.entries.has(clean)) return false
    const parent = parentPath(clean)
    this.ensureFolder(parent)
    this.entries.set(clean, { name: baseName(clean), path: clean, kind, parent, status: this.status.get(clean) ?? null, ignored })
    if (kind === 'folder') this.kids.set(clean, [])
    this.kids.get(parent)?.push(clean)
    return true
  }

  private place(path: string): void {
    const entry = this.entries.get(path) as TreeEntry
    const list = this.kids.get(entry.parent) as string[]
    const at = list.indexOf(path)
    if (at >= 0) list.splice(at, 1)
    let low = 0
    let high = list.length
    while (low < high) {
      const mid = (low + high) >> 1
      if (compareEntries(this.entries.get(list[mid]) as TreeEntry, entry) < 0) low = mid + 1
      else high = mid
    }
    list.splice(low, 0, path)
  }

  /** Adds one entry (and the folders above it) in sorted place. False when it was there already. */
  add(path: string, kind: EntryKind, ignored = false): boolean {
    const clean = path.replace(/\\/g, '/').replace(/\/+$/, '')
    if (!this.insertRaw(clean, kind, ignored)) return false
    const entry = this.entries.get(clean) as TreeEntry
    const list = this.kids.get(entry.parent) as string[]
    list.pop()
    this.place(clean)
    for (let folder = entry.parent; folder !== ''; folder = parentPath(folder)) this.reorder(folder)
    this.recountPath(clean)
    this.version += 1
    return true
  }

  private reorder(folder: string): void {
    const entry = this.entries.get(folder)
    const list = entry ? this.kids.get(entry.parent) : undefined
    if (!entry || !list || list.at(-1) !== folder) return
    list.pop()
    this.place(folder)
  }

  /** Removes an entry and everything below it. A removed file that git still reports keeps its row until the status refreshes. */
  remove(path: string): boolean {
    const entry = this.entries.get(path)
    if (!entry) return false
    const list = this.kids.get(entry.parent)
    const at = list ? list.indexOf(path) : -1
    if (list && at >= 0) list.splice(at, 1)
    const drop = (current: string): void => {
      const item = this.entries.get(current)
      if (!item) return
      for (const child of this.kids.get(current) ?? []) drop(child)
      this.kids.delete(current)
      this.entries.delete(current)
    }
    drop(path)
    this.recount()
    this.version += 1
    return true
  }

  /** Renames or moves an entry with everything below it. False when `from` is unknown or `to` is taken. */
  move(from: string, to: string): boolean {
    const entry = this.entries.get(from)
    if (!entry || this.entries.has(to)) return false
    const subtree: TreeEntry[] = []
    const gather = (path: string): void => {
      const item = this.entries.get(path)
      if (!item) return
      subtree.push(item)
      for (const child of this.kids.get(path) ?? []) gather(child)
    }
    gather(from)
    const kind = entry.kind
    this.remove(from)
    this.add(to, kind, entry.ignored)
    for (const item of subtree.slice(1)) this.add(`${to}${item.path.slice(from.length)}`, item.kind, item.ignored)
    return true
  }

  /** Applies a watcher batch: entries that appeared are added, entries that vanished are removed. Returns whether anything changed. */
  patch(changes: readonly PatchChange[], showIgnored: boolean): boolean {
    let changed = false
    for (const change of changes) {
      if (change.kind === null) {
        if (this.remove(change.path)) changed = true
        continue
      }
      if (change.ignored && !showIgnored) {
        if (this.remove(change.path)) changed = true
        continue
      }
      const known = this.entries.get(change.path)
      if (known && known.kind !== change.kind) {
        this.remove(change.path)
        changed = true
      }
      if (this.add(change.path, change.kind, change.ignored === true)) changed = true
      else if (known && known.ignored !== (change.ignored === true) && known.kind === change.kind) {
        known.ignored = change.ignored === true
        this.version += 1
        changed = true
      }
    }
    return changed
  }

  /** Replaces the git status. Changed files that are not listed (deleted ones) get a row. */
  setStatus(status: ReadonlyMap<string, StatusLetter>): void {
    this.status = new Map(status)
    for (const entry of this.entries.values()) if (entry.kind === 'file') entry.status = this.status.get(entry.path) ?? null
    for (const path of status.keys()) {
      if (this.entries.has(path)) continue
      this.add(path, 'file')
    }
    this.recount()
    this.version += 1
  }

  private recountPath(path: string): void {
    const entry = this.entries.get(path)
    if (!entry || entry.status === null) return
    for (let folder = entry.parent; folder !== ''; folder = parentPath(folder)) this.counts.set(folder, (this.counts.get(folder) ?? 0) + 1)
  }

  private recount(): void {
    this.counts = new Map()
    for (const entry of this.entries.values()) if (entry.kind === 'file' && entry.status !== null) this.recountPath(entry.path)
  }

  /** Paths matching a filter (names, case-insensitive, every word) with the folders above them. Null when the filter is empty. */
  visibleFor(filter: string): Set<string> | null {
    const words = filter.trim().toLowerCase().split(/\s+/).filter(Boolean)
    if (words.length === 0) return null
    const shown = new Set<string>()
    for (const entry of this.entries.values()) {
      const name = entry.name.toLowerCase()
      if (!words.every((word) => name.includes(word))) continue
      shown.add(entry.path)
      for (let folder = entry.parent; folder !== '' && !shown.has(folder); folder = parentPath(folder)) shown.add(folder)
    }
    return shown
  }

  /** The visible rows: folders first, open folders descended into. With a filter only matches and their folders show, all unfolded. */
  rows(isOpen: (path: string) => boolean, visible: ReadonlySet<string> | null = null): ModelRow[] {
    const out: ModelRow[] = []
    const walk = (folder: string, depth: number): void => {
      const all = this.kids.get(folder) ?? []
      const list = visible ? all.filter((path) => visible.has(path)) : all
      list.forEach((path, index) => {
        const node = this.entries.get(path) as TreeEntry
        out.push({ node, depth, index, size: list.length })
        if (node.kind === 'folder' && (visible ? true : isOpen(path))) walk(path, depth + 1)
      })
    }
    walk('', 0)
    return out
  }
}
