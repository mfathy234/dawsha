/** Represents a process row with its ID, parent ID, name, and private memory usage. */
export interface ProcessRow {
  pid: number
  ppid: number
  name: string
  privateBytes: number
}

/** Returns the root process and all its descendants using breadth-first search. */
export function descendants(rows: readonly ProcessRow[], rootPid: number): ProcessRow[] {
  const root = rows.find((r) => r.pid === rootPid)
  if (!root) {
    return []
  }

  const result: ProcessRow[] = []
  const queue: ProcessRow[] = [root]
  const visited = new Set<number>()
  visited.add(rootPid)

  while (queue.length > 0) {
    const current = queue.shift()!
    result.push(current)

    for (const row of rows) {
      if (row.ppid === current.pid && !visited.has(row.pid)) {
        visited.add(row.pid)
        queue.push(row)
      }
    }
  }

  return result
}

/** Sums private bytes and counts processes in the tree starting from a root PID. */
export function treeTotal(rows: readonly ProcessRow[], rootPid: number): {
  total: number
  count: number
  byName: Record<string, number>
} {
  const treeRows = descendants(rows, rootPid)
  let total = 0
  let count = 0
  const byName: Record<string, number> = {}

  for (const row of treeRows) {
    total += row.privateBytes
    count++
    byName[row.name] = (byName[row.name] || 0) + row.privateBytes
  }

  return { total, count, byName }
}

/** Parses PowerShell CIM JSON output into an array of ProcessRow objects. */
export function parseCimJson(text: string): ProcessRow[] {
  const trimmed = text.trim()
  if (!trimmed) {
    return []
  }

  const data = JSON.parse(trimmed)
  const list = Array.isArray(data) ? data : [data]

  const result: ProcessRow[] = []
  for (const item of list) {
    if (item === null || typeof item !== 'object') {
      continue
    }
    const pid = Number(item.ProcessId)
    const ppid = Number(item.ParentProcessId)

    if (!Number.isFinite(pid) || !Number.isFinite(ppid)) {
      continue
    }

    let privateBytes = 0
    const rawPrivate = item.PrivatePageCount
    if (typeof rawPrivate === 'number') {
      privateBytes = rawPrivate
    } else if (typeof rawPrivate === 'string' && rawPrivate.trim() !== '') {
      const parsed = Number(rawPrivate)
      if (Number.isFinite(parsed)) {
        privateBytes = parsed
      }
    }

    result.push({
      pid,
      ppid,
      name: String(item.Name ?? ''),
      privateBytes,
    })
  }

  return result
}
