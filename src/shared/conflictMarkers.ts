import { splitLines } from './lineDiff'

/** A git conflict in a file: the line numbers (1-based) of its markers and the two sides. */
export interface MarkerConflict {
  start: number
  middle: number
  end: number
  ours: string[]
  theirs: string[]
  base?: string[]
}

export function hasConflictMarkers(text: string): boolean {
  return text.includes('<<<<<<<') && text.includes('>>>>>>>')
}

export function parseConflictMarkers(text: string): MarkerConflict[] {
  if (!hasConflictMarkers(text)) return []
  const lines = splitLines(text)
  const found: MarkerConflict[] = []
  let start = -1
  let baseAt = -1
  let middle = -1
  lines.forEach((line, index) => {
    if (line.startsWith('<<<<<<< ') || line === '<<<<<<<') { start = index; baseAt = -1; middle = -1 }
    else if (start >= 0 && middle < 0 && line.startsWith('|||||||')) baseAt = index
    else if (start >= 0 && middle < 0 && line === '=======') middle = index
    else if (start >= 0 && middle >= 0 && (line.startsWith('>>>>>>> ') || line === '>>>>>>>')) {
      const oursEnd = baseAt >= 0 ? baseAt : middle
      found.push({
        start: start + 1,
        middle: middle + 1,
        end: index + 1,
        ours: lines.slice(start + 1, oursEnd),
        theirs: lines.slice(middle + 1, index),
        ...(baseAt >= 0 ? { base: lines.slice(baseAt + 1, middle) } : {})
      })
      start = -1
      middle = -1
      baseAt = -1
    }
  })
  return found
}

export type MarkerChoice = 'ours' | 'theirs' | 'both'

/** The text with one conflict replaced by the chosen side. */
export function resolveMarker(text: string, conflict: MarkerConflict, choice: MarkerChoice): string {
  const lines = splitLines(text)
  const keep = choice === 'ours' ? conflict.ours : choice === 'theirs' ? conflict.theirs : [...conflict.ours, ...conflict.theirs]
  const eol = text.includes('\r\n') ? '\r\n' : '\n'
  return [...lines.slice(0, conflict.start - 1), ...keep, ...lines.slice(conflict.end)].join(eol)
}
