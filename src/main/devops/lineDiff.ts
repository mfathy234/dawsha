/** One changed range: lines [fromA, toA) of the old text became lines [fromB, toB) of the new one. */
export interface LineChange {
  fromA: number
  toA: number
  fromB: number
  toB: number
}

/**
 * Myers' O(ND) diff over whole lines. Lives in the main process, which cannot load the editor's
 * diff package (the installer ships that one only inside the renderer bundle).
 * Returns null when the texts differ by more than maxEdits lines, so a huge rewrite stays cheap.
 */
export function lineDiff(a: readonly string[], b: readonly string[], maxEdits = 4_000): LineChange[] | null {
  let start = 0
  while (start < a.length && start < b.length && a[start] === b[start]) start++
  let endA = a.length
  let endB = b.length
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA--; endB-- }
  const n = endA - start
  const m = endB - start
  if (n === 0 && m === 0) return []
  if (n === 0 || m === 0) return [{ fromA: start, toA: endA, fromB: start, toB: endB }]

  const max = Math.min(n + m, maxEdits)
  const offset = max + 1
  const v = new Int32Array(2 * max + 3)
  const trace: Int32Array[] = []
  let found = -1
  for (let d = 0; d <= max && found < 0; d++) {
    trace.push(v.slice())
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[offset + k - 1] < v[offset + k + 1]) ? v[offset + k + 1] : v[offset + k - 1] + 1
      let y = x - k
      while (x < n && y < m && a[start + x] === b[start + y]) { x++; y++ }
      v[offset + k] = x
      if (x >= n && y >= m) { found = d; break }
    }
  }
  if (found < 0) return null

  // Walk the saved frontiers back from the end, recording each line that was removed or added.
  const removed: number[] = []
  const added: number[] = []
  let x = n
  let y = m
  for (let d = found; d > 0; d--) {
    const previous = trace[d]
    const k = x - y
    const down = k === -d || (k !== d && previous[offset + k - 1] < previous[offset + k + 1])
    const prevK = down ? k + 1 : k - 1
    const prevX = previous[offset + prevK]
    const prevY = prevX - prevK
    while (x > prevX && y > prevY) { x--; y-- }
    if (down) added.push(start + prevY)
    else removed.push(start + prevX)
    x = prevX
    y = prevY
  }
  removed.reverse()
  added.reverse()
  return groupChanges(a, b, start, removed, added)
}

/** Joins single removed and added lines into contiguous ranges, pairing each with its position on the other side. */
function groupChanges(a: readonly string[], b: readonly string[], start: number, removed: number[], added: number[]): LineChange[] {
  const removedSet = new Set(removed)
  const addedSet = new Set(added)
  const changes: LineChange[] = []
  let i = start
  let j = start
  while (i < a.length || j < b.length) {
    if (!removedSet.has(i) && !addedSet.has(j)) {
      if (i >= a.length || j >= b.length) break
      i++
      j++
      continue
    }
    const change = { fromA: i, toA: i, fromB: j, toB: j }
    while (removedSet.has(i)) i++
    while (addedSet.has(j)) j++
    change.toA = i
    change.toB = j
    changes.push(change)
  }
  return changes
}
