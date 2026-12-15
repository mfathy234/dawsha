import { detectEol, diffHunks, splitLines, type LineHunk } from './lineDiff'

export type MergeChunk =
  | { type: 'ok'; lines: string[] }
  | { type: 'conflict'; base: string[]; mine: string[]; theirs: string[] }

export type Resolution = 'mine' | 'theirs' | 'both' | 'base'

const sameLines = (a: readonly string[], b: readonly string[]): boolean => a.length === b.length && a.every((line, index) => line === b[index])

function applyHunks(base: readonly string[], from: number, to: number, hunks: readonly LineHunk[]): string[] {
  const out: string[] = []
  let at = from
  for (const hunk of hunks) {
    out.push(...base.slice(at, hunk.start), ...hunk.lines)
    at = hunk.end
  }
  out.push(...base.slice(at, to))
  return out
}

/** Three-way merge of line lists. Changes only one side made apply; the same change on both sides applies once; overlapping different changes are conflicts. */
export function diff3Lines(base: readonly string[], mine: readonly string[], theirs: readonly string[]): MergeChunk[] {
  const tagged = [
    ...diffHunks(base, mine).map((hunk) => ({ hunk, side: 'mine' as const })),
    ...diffHunks(base, theirs).map((hunk) => ({ hunk, side: 'theirs' as const }))
  ].sort((x, y) => x.hunk.start - y.hunk.start || x.hunk.end - y.hunk.end)
  const chunks: MergeChunk[] = []
  const push = (lines: string[]): void => {
    if (lines.length === 0) return
    const last = chunks[chunks.length - 1]
    if (last?.type === 'ok') last.lines.push(...lines)
    else chunks.push({ type: 'ok', lines })
  }
  let at = 0
  let index = 0
  while (index < tagged.length) {
    const start = tagged[index].hunk.start
    let end = tagged[index].hunk.end
    const group = [tagged[index]]
    index++
    while (index < tagged.length && tagged[index].hunk.start <= end) {
      end = Math.max(end, tagged[index].hunk.end)
      group.push(tagged[index])
      index++
    }
    push(base.slice(at, start) as string[])
    at = end
    const mineHunks = group.filter((entry) => entry.side === 'mine').map((entry) => entry.hunk)
    const theirHunks = group.filter((entry) => entry.side === 'theirs').map((entry) => entry.hunk)
    const mineLines = applyHunks(base, start, end, mineHunks)
    const theirLines = applyHunks(base, start, end, theirHunks)
    if (theirHunks.length === 0) push(mineLines)
    else if (mineHunks.length === 0 || sameLines(mineLines, theirLines)) push(theirLines)
    else chunks.push({ type: 'conflict', base: base.slice(start, end) as string[], mine: mineLines, theirs: theirLines })
  }
  push(base.slice(at) as string[])
  return chunks
}

export interface MergeResult {
  chunks: MergeChunk[]
  eol: '\r\n' | '\n'
}

export function diff3Merge(base: string, mine: string, theirs: string): MergeResult {
  return { chunks: diff3Lines(splitLines(base), splitLines(mine), splitLines(theirs)), eol: detectEol(mine, theirs, base) }
}

export const conflictCount = (chunks: readonly MergeChunk[]): number => chunks.filter((chunk) => chunk.type === 'conflict').length

export function resolutionLines(chunk: Extract<MergeChunk, { type: 'conflict' }>, choice: Resolution): string[] {
  return choice === 'mine' ? chunk.mine : choice === 'theirs' ? chunk.theirs : choice === 'both' ? [...chunk.mine, ...chunk.theirs] : chunk.base
}

/** The merged text. `resolutions` is by conflict index; an unresolved conflict is written with git-style markers so it can never pass for clean text. */
export function mergedText(result: MergeResult, resolutions: ReadonlyArray<Resolution | null | undefined>): string {
  const lines: string[] = []
  let conflict = 0
  for (const chunk of result.chunks) {
    if (chunk.type === 'ok') { lines.push(...chunk.lines); continue }
    const choice = resolutions[conflict++]
    if (choice) lines.push(...resolutionLines(chunk, choice))
    else lines.push('<<<<<<< mine', ...chunk.mine, '=======', ...chunk.theirs, '>>>>>>> theirs')
  }
  return lines.join(result.eol)
}

export const allResolved = (result: MergeResult, resolutions: ReadonlyArray<Resolution | null | undefined>): boolean =>
  result.chunks.filter((chunk) => chunk.type === 'conflict').every((_chunk, index) => Boolean(resolutions[index]))
