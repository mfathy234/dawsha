import { lstat, readdir } from 'node:fs/promises'
import { join } from 'node:path'

const MAX_ENTRIES = 150_000

export interface Size {
  bytes: number
  capped: boolean
}

/** Bytes used by the files under a folder. Links are not followed; a very large tree is counted only up to a limit. */
export async function folderSize(root: string): Promise<Size> {
  let bytes = 0
  let seen = 0
  const pending = [root]
  while (pending.length > 0) {
    const dir = pending.pop() as string
    let entries
    try {
      entries = await readdir(dir, { withFileTypes: true })
    } catch {
      continue
    }
    for (const entry of entries) {
      seen += 1
      if (seen > MAX_ENTRIES) return { bytes, capped: true }
      const full = join(dir, entry.name)
      if (entry.isDirectory()) pending.push(full)
      else if (entry.isFile()) bytes += await lstat(full).then((info) => info.size, () => 0)
    }
  }
  return { bytes, capped: false }
}
