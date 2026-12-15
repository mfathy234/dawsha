import { notifySaved } from './runApi'
import { relativeToFolder } from './runtime'

/** A document of the checkout was written to disk. */
export function documentSaved(folder: string, path: string): void {
  notifySaved(folder, relativeToFolder(path))
}
