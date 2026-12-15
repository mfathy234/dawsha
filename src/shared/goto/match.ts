const MAX_QUERY = 48
const MAX_TEXT = 256
const NONE = -1_000_000

const MATCH = 10
const BOUNDARY = 100
const CONSECUTIVE = 60
const FIRST_CHAR = 50
const GAP = 3
const LEADING = 1
const LEADING_CAP = 30
const PREFIX = 120
const EXACT = 400

const matrix = new Int32Array(MAX_QUERY * MAX_TEXT)
const rowCounts = new Int32Array(MAX_QUERY)
const occurrences = new Int32Array(MAX_QUERY * MAX_TEXT)
const queryLower = new Uint16Array(MAX_QUERY)
const queryUpper = new Uint8Array(MAX_QUERY)

export interface TextMatch {
  score: number
  indexes: number[]
}

const isUpper = (c: number): boolean => c >= 65 && c <= 90
const isLower = (c: number): boolean => c >= 97 && c <= 122
const isDigit = (c: number): boolean => c >= 48 && c <= 57
const isWord = (c: number): boolean => isUpper(c) || isLower(c) || isDigit(c) || c > 127

/** One bit per letter, one for digits and one for any other character: a text can only match a query whose bits it has. */
export function letterMask(text: string): number {
  let mask = 0
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i)
    const folded = c | 32
    mask |= folded >= 97 && folded <= 122 ? 1 << (folded - 97) : c >= 48 && c <= 57 ? 1 << 26 : 1 << 27
  }
  return mask
}

function boundary(text: string, i: number): boolean {
  if (i === 0) return true
  const c = text.charCodeAt(i)
  const p = text.charCodeAt(i - 1)
  if (!isWord(p)) return true
  if (isUpper(c) && !isUpper(p)) return true
  if (isDigit(c) && !isDigit(p)) return true
  return isUpper(c) && isUpper(p) && i + 1 < text.length && isLower(text.charCodeAt(i + 1))
}

const baseScore = (text: string, j: number): number => MATCH + (boundary(text, j) ? BOUNDARY : 0) + (j === 0 ? FIRST_CHAR : 0)

const head = new Int8Array(128).fill(-1)
const chain = new Int8Array(MAX_QUERY)
let loaded = 0

/** Loads a query into the shared buffers, dropping spaces. Returns its length, or -1 when it is too long to match. */
export function loadQuery(query: string): number {
  for (let i = 0; i < loaded; i++) head[queryLower[i] & 127] = -1
  loaded = 0
  let m = 0
  for (let i = 0; i < query.length; i++) {
    const c = query.charCodeAt(i)
    if (c === 32) continue
    if (m >= MAX_QUERY) return -1
    queryLower[m] = isUpper(c) ? c + 32 : c
    queryUpper[m] = isUpper(c) ? 1 : 0
    m++
  }
  for (let i = m - 1; i >= 0; i--) {
    chain[i] = head[queryLower[i] & 127]
    head[queryLower[i] & 127] = i
  }
  loaded = m
  return m
}

/**
 * Scores the loaded query against a text; `lower` is the same text in lower case. Returns null when it does not match.
 * One pass over the text finds where each query letter occurs, then only those places are scored. Uses shared buffers and
 * allocates nothing; `traceback` reads the letters of the match straight after.
 */
export function scoreLoaded(m: number, text: string, lower: string): number | null {
  const n = Math.min(text.length, MAX_TEXT)
  if (m === 0) return 0
  if (m > n) return null
  for (let i = 0; i < m; i++) rowCounts[i] = 0
  for (let j = 0; j < n; j++) {
    let i = head[lower.charCodeAt(j) & 127]
    while (i >= 0) {
      if (queryLower[i] === lower.charCodeAt(j) && (queryUpper[i] === 0 || isUpper(text.charCodeAt(j)))) occurrences[i * MAX_TEXT + rowCounts[i]++] = j
      i = chain[i]
    }
  }
  for (let i = 0; i < m; i++) if (rowCounts[i] === 0) return null
  for (let k = 0; k < rowCounts[0]; k++) {
    const p = occurrences[k]
    matrix[p] = baseScore(text, p) - (p < LEADING_CAP ? p : LEADING_CAP) * LEADING
  }
  for (let i = 1; i < m; i++) {
    const row = i * MAX_TEXT
    const prev = row - MAX_TEXT
    const count = rowCounts[i]
    const prevCount = rowCounts[i - 1]
    let seen = 0
    let run = NONE
    let kept = 0
    for (let k = 0; k < count; k++) {
      const p = occurrences[row + k]
      while (seen < prevCount && occurrences[prev + seen] < p) {
        const q = occurrences[prev + seen]
        const value = matrix[prev + q] + GAP * q
        if (value > run) run = value
        seen++
      }
      if (seen === 0) continue
      let best = run - GAP * (p - 1)
      if (occurrences[prev + seen - 1] === p - 1) {
        const joined = matrix[prev + p - 1] + CONSECUTIVE
        if (joined > best) best = joined
      }
      matrix[row + p] = baseScore(text, p) + best
      occurrences[row + kept++] = p
    }
    if (kept === 0) return null
    rowCounts[i] = kept
  }
  const last = (m - 1) * MAX_TEXT
  let best = NONE
  for (let k = 0; k < rowCounts[m - 1]; k++) {
    const value = matrix[last + occurrences[last + k]]
    if (value > best) best = value
  }
  let bonus = 0
  if (lower.length >= m) {
    let same = true
    for (let i = 0; i < m && same; i++) same = lower.charCodeAt(i) === queryLower[i]
    if (same) bonus = lower.length === m ? EXACT : PREFIX
  }
  return best + bonus - text.length
}

/** The positions of the letters of the match just scored by `scoreLoaded`. */
export function traceback(m: number, text: string): number[] {
  const last = (m - 1) * MAX_TEXT
  let j = -1
  let best = NONE
  for (let k = 0; k < rowCounts[m - 1]; k++) {
    const p = occurrences[last + k]
    if (matrix[last + p] > best) { best = matrix[last + p]; j = p }
  }
  const out = new Array<number>(m)
  for (let i = m - 1; i >= 0; i--) {
    out[i] = j
    if (i === 0) break
    const prev = (i - 1) * MAX_TEXT
    const target = matrix[i * MAX_TEXT + j] - baseScore(text, j)
    let found = -1
    const total = rowCounts[i - 1]
    for (let k = total - 1; k >= 0; k--) {
      const q = occurrences[prev + k]
      if (q >= j) continue
      const value = matrix[prev + q]
      if ((q === j - 1 && value + CONSECUTIVE === target) || value - GAP * (j - 1 - q) === target) { found = q; break }
    }
    j = found
  }
  return out
}

/** A text's match for a query with the positions of its letters, or null. For the few rows that are shown, not the hot loop. */
export function matchText(query: string, text: string): TextMatch | null {
  const m = loadQuery(query)
  if (m < 0) return null
  if (m === 0) return { score: 0, indexes: [] }
  const lower = text.length === text.toLowerCase().length ? text.toLowerCase() : text
  const score = scoreLoaded(m, text, lower)
  return score === null ? null : { score, indexes: traceback(m, text) }
}

/** Positions to half-open [start, end) ranges. */
export function mergeRanges(indexes: readonly number[]): Array<[number, number]> {
  const ranges: Array<[number, number]> = []
  for (const index of indexes) {
    const last = ranges[ranges.length - 1]
    if (last && last[1] === index) last[1] = index + 1
    else ranges.push([index, index + 1])
  }
  return ranges
}
