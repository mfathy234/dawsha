import { toProjectPath } from '../../shared/projectPaths'
import type { EntryKind } from '../../shared/explorerIpc'
import { api } from '../api'
import type { PathMove } from './treeAction'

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
