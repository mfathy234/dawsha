import { realpathSync } from 'node:fs'
import { realpath } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'

export async function canonicalPath(file: string): Promise<string> {
  try {
    return await realpath(file)
  } catch {
    const parent = dirname(file)
    if (parent === file) return file
    return join(await canonicalPath(parent), basename(file))
  }
}

/** The real path of the deepest folder that exists plus the missing rest, so a vanished folder still compares equal through a symlinked parent such as /var -> /private/var. */
export function canonicalPathSync(file: string): string {
  try {
    return realpathSync.native(file)
  } catch {
    const parent = dirname(file)
    if (parent === file) return file
    return join(canonicalPathSync(parent), basename(file))
  }
}
