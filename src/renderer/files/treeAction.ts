import { toProjectPath } from '../../shared/projectPaths'
import { nameOf } from '../../shared/entryName'
import type { EntryKind } from '../../shared/explorerIpc'
import { api } from '../api'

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

export interface OpsEnv {
  folder: string
  prefix: string
}

export async function createOnDisk(env: OpsEnv, path: string, kind: EntryKind): Promise<string | null> {
  const result = await api.explorer.create(env.folder, toProjectPath(env.prefix, path), kind).catch((error: Error) => ({ ok: false as const, error: error.message }))
  return result.ok ? null : result.error
}

/** Moves one by one and stops at the first refusal; returns what was done and the reason it stopped. */
export async function moveOnDisk(env: OpsEnv, moves: readonly PathMove[]): Promise<{ done: PathMove[]; error: string | null }> {
  const done: PathMove[] = []
  for (const move of moves) {
    const result = await api.explorer.move(env.folder, toProjectPath(env.prefix, move.from), toProjectPath(env.prefix, move.to)).catch((error: Error) => ({ ok: false as const, error: error.message }))
    if (!result.ok) return { done, error: result.error }
    done.push(move)
  }
  return { done, error: null }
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
