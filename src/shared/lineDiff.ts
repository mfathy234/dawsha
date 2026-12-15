export type LineOp = { type: 'same' | 'del' | 'add'; line: string }

/** A change that replaces `base[start, end)` with `lines`. */
export interface LineHunk {
  start: number
  end: number
  lines: string[]
}

const MAX_CELLS = 4_000_000

export const splitLines = (text: string): string[] => text.split(/\r?\n/)

export function detectEol(...texts: string[]): '\r\n' | '\n' {
  for (const text of texts) {
    const at = text.indexOf('\n')
    if (at > 0) return text[at - 1] === '\r' ? '\r\n' : '\n'
  }
  return '\n'
}

/** The longest-common-subsequence match of two line lists as index pairs. Common ends are peeled first; a huge middle becomes one replace. */
function matchPairs(a: readonly string[], b: readonly string[]): Array<[number, number]> {
  let head = 0
  while (head < a.length && head < b.length && a[head] === b[head]) head++
  let tail = 0
  while (tail < a.length - head && tail < b.length - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++
  const pairs: Array<[number, number]> = []
  for (let i = 0; i < head; i++) pairs.push([i, i])
  const n = a.length - head - tail
  const m = b.length - head - tail
  if (n > 0 && m > 0 && n * m <= MAX_CELLS) {
    const width = m + 1
    const table = new Uint32Array((n + 1) * width)
    for (let i = n - 1; i >= 0; i--) {
      for (let j = m - 1; j >= 0; j--) {
        table[i * width + j] = a[head + i] === b[head + j] ? table[(i + 1) * width + j + 1] + 1 : Math.max(table[(i + 1) * width + j], table[i * width + j + 1])
      }
    }
    let i = 0
    let j = 0
    while (i < n && j < m) {
      if (a[head + i] === b[head + j]) { pairs.push([head + i, head + j]); i++; j++ }
      else if (table[(i + 1) * width + j] >= table[i * width + j + 1]) i++
      else j++
    }
  }
  for (let k = 0; k < tail; k++) pairs.push([a.length - tail + k, b.length - tail + k])
  return pairs
}

export function diffLines(a: readonly string[], b: readonly string[]): LineOp[] {
  const ops: LineOp[] = []
  let i = 0
  let j = 0
  for (const [x, y] of [...matchPairs(a, b), [a.length, b.length] as [number, number]]) {
    while (i < x) ops.push({ type: 'del', line: a[i++] })
    while (j < y) ops.push({ type: 'add', line: b[j++] })
    if (x < a.length) { ops.push({ type: 'same', line: a[x] }); i++; j++ }
  }
  return ops
}

/** The edits that turn `base` into `other`, as replacements of base ranges. */
export function diffHunks(base: readonly string[], other: readonly string[]): LineHunk[] {
  const hunks: LineHunk[] = []
  let i = 0
  let j = 0
  for (const [x, y] of [...matchPairs(base, other), [base.length, other.length] as [number, number]]) {
    if (i < x || j < y) hunks.push({ start: i, end: x, lines: other.slice(j, y) })
    i = x + 1
    j = y + 1
  }
  return hunks
}
