import { nameOf, parentOf } from '../../shared/entryName'
import type { TreeModel } from './treeModel'

/** The names already used in a folder, for the duplicate check of the inline name box. */
export function siblingNames(model: TreeModel, folder: string): string[] {
  return model.childrenOf(folder).map(nameOf)
}

/** Where a new entry goes when the cursor is on `path`: inside a folder, beside a file, at the top with nothing. */
export function newEntryParent(model: TreeModel, path: string | null): string {
  if (!path) return ''
  const entry = model.get(path)
  if (!entry) return ''
  return entry.kind === 'folder' ? entry.path : parentOf(entry.path)
}

/** The part of a file name before its extension, as far as the name box selects when renaming. */
export function stemEnd(name: string): number {
  const dot = name.lastIndexOf('.')
  return dot > 0 ? dot : name.length
}
