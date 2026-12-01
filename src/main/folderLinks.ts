import { lstat, readdir, rmdir, unlink } from 'node:fs/promises'
import { join } from 'node:path'

const MAX_ENTRIES = 400_000

export interface LinkScan {
  links: string[]
  /** More entries than can be checked, or a folder that could not be read: removing the folder is not safe to attempt. */
  tooLarge: boolean
}

/**
 * Every symlink and directory junction under a folder. The walk never enters a link, so a node_modules
 * junction to another checkout is listed, not read. Windows reports junctions as symbolic links here.
 */
export async function scanLinks(root: string): Promise<LinkScan> {
  const links: string[] = []
  const pending = [root]
  let seen = 0
  while (pending.length > 0) {
    const dir = pending.pop() as string
    let entries
    try {
      entries = await readdir(dir, { withFileTypes: true })
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') continue
      return { links, tooLarge: true }
    }
    for (const entry of entries) {
      seen += 1
      if (seen > MAX_ENTRIES) return { links, tooLarge: true }
      const full = join(dir, entry.name)
      if (entry.isSymbolicLink()) links.push(full)
      else if (entry.isDirectory()) pending.push(full)
      else if (!entry.isFile() && (await lstat(full).then((info) => info.isSymbolicLink(), () => false))) links.push(full)
    }
  }
  return { links, tooLarge: false }
}

const gone = (path: string): Promise<boolean> => lstat(path).then(() => false, (error: NodeJS.ErrnoException) => error.code === 'ENOENT')

/** Removes the link itself, never what it points to. A directory junction goes with rmdir when unlink refuses it. */
async function unlinkOne(path: string): Promise<boolean> {
  try {
    await unlink(path)
  } catch {
    try {
      await rmdir(path)
    } catch {
      return false
    }
  }
  return gone(path)
}

/** Unlinks every link in the folder and checks each is gone. Returns the first one that stayed, or null. */
export async function unlinkAll(links: readonly string[]): Promise<string | null> {
  for (const link of links) {
    if (!(await unlinkOne(link))) return link
  }
  return null
}

/**
 * Unlinks every symlink and junction under a folder, then scans again to prove none is left.
 * Returns why the folder is not safe to delete, or null once it holds no link at all.
 */
export async function detachLinks(root: string): Promise<string | null> {
  const first = await scanLinks(root)
  if (first.tooLarge) return `${root} is too large to check for links, so it was kept.`
  const stuck = await unlinkAll(first.links)
  if (stuck) return `Could not unlink ${stuck}, so ${root} was kept.`
  const second = await scanLinks(root)
  if (second.tooLarge || second.links.length > 0) return `${second.links[0] ?? root} is still a link, so ${root} was kept.`
  return null
}
