/** Everything a merge tool needs to settle a file that changed on disk while it had unsaved edits. */
export interface DiskConflict {
  folder: string
  /** The repo-relative path. */
  path: string
  /** The text in the editor. */
  mine: string
  /** The text on disk now. */
  theirs: string
  /** The text the editor last read from disk: the common ancestor of the two. */
  base: string
  /** Puts the merged text in the editor, still unsaved, and clears the conflict. */
  resolve(merged: string): void
}

export type DiskConflictHandler = (conflict: DiskConflict) => void

const handlers = new Set<DiskConflictHandler>()

/** A merge feature registers itself here; the conflict bar then offers "Merge…" and hands it the conflict. Returns the unsubscribe. */
export function onDiskConflict(handler: DiskConflictHandler): () => void {
  handlers.add(handler)
  return () => handlers.delete(handler)
}

export const hasDiskConflictHandler = (): boolean => handlers.size > 0

export function offerDiskConflict(conflict: DiskConflict): void {
  for (const handler of handlers) handler(conflict)
}
