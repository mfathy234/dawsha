const NAME = /^[A-Za-z_$][\w$]*$/
const WORD_CHAR = /[\w$]/

export interface LineIdentifier {
  name: string
  /** 0-based columns, `to` exclusive. */
  from: number
  to: number
}

/** True when a character index of a line sits inside a string or after a line comment marker, by a plain scan of the line. */
function inLiteral(line: string, index: number): boolean {
  let quote: string | null = null
  for (let at = 0; at < index; at += 1) {
    const char = line[at]
    if (quote) {
      if (char === '\\') at += 1
      else if (char === quote) quote = null
    } else if (char === '"' || char === "'" || char === '`') quote = char
    else if (char === '/' && line[at + 1] === '/') return true
    else if (char === '#' && /^\s*$/.test(line.slice(0, at))) return true
  }
  return quote !== null
}

/** The name at a column of one line, or null in comments, strings and blank spots. */
export function identifierIn(line: string, column: number): LineIdentifier | null {
  const at = Math.min(Math.max(column, 0), line.length)
  let start = at
  let end = at
  while (start > 0 && WORD_CHAR.test(line[start - 1])) start -= 1
  while (end < line.length && WORD_CHAR.test(line[end])) end += 1
  const name = line.slice(start, end)
  if (!NAME.test(name) || inLiteral(line, start)) return null
  return { name, from: start, to: end }
}
