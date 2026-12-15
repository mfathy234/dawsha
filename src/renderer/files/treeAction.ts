import { nameOf } from '../../shared/entryName'
import type { EntryKind } from '../../shared/explorerIpc'

export interface PathMove {
  from: string
  to: string
  kind: EntryKind
}

type MovedListener = (moves: readonly PathMove[]) => void

const listeners = new Set<MovedListener>()

/** Tells the editor tabs which paths were renamed or moved (repo relative) so open files follow them. Returns a function that stops listening. */
export function onPathsMoved(listener: MovedListener): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export function emitPathsMoved(moves: readonly PathMove[]): void {
  if (moves.length === 0) return
  for (const listener of [...listeners]) listener(moves)
}

export interface DeletePrompt {
  title: string
  body: string
  confirmLabel: string
}

const LISTED_NAMES = 5

/** The words of the delete confirmation: the title and the button both name what goes. */
export function deletePrompt(targets: ReadonlyArray<{ path: string; kind: EntryKind }>, dirty: readonly string[], destination: string): DeletePrompt {
  const names = targets.map((target) => nameOf(target.path))
  const single = targets.length === 1
  const label = single ? names[0] : `${targets.length} items`
  const listed = names.slice(0, LISTED_NAMES).join(', ') + (names.length > LISTED_NAMES ? ` and ${names.length - LISTED_NAMES} more` : '')
  const folders = targets.some((target) => target.kind === 'folder')
  const lines = [
    single ? targets[0].path : listed,
    folders ? 'Folders include everything inside them.' : '',
    dirty.length > 0 ? `Unsaved changes will be discarded in:\n${dirty.join('\n')}` : '',
    `${single ? 'It moves' : 'They move'} to the ${destination}.`
  ].filter(Boolean)
  return { title: `Delete ${label}?`, body: lines.join('\n'), confirmLabel: `Delete ${label}` }
}
