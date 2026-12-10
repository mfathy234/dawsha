export interface VariableToken {
  from: number
  to: number
  name: string
}

const PATTERN = /\{\{\s*([^{}\s][^{}\n]*?)\s*\}\}/g

export function scanVariables(text: string): VariableToken[] {
  const found: VariableToken[] = []
  for (const match of text.matchAll(PATTERN)) found.push({ from: match.index ?? 0, to: (match.index ?? 0) + match[0].length, name: match[1] })
  return found
}

export const variableAt = (text: string, offset: number): VariableToken | null => scanVariables(text).find((token) => offset >= token.from && offset <= token.to) ?? null

export type TextPart = { text: string; name: string | null }

export function splitVariables(text: string): TextPart[] {
  const parts: TextPart[] = []
  let at = 0
  for (const token of scanVariables(text)) {
    if (token.from > at) parts.push({ text: text.slice(at, token.from), name: null })
    parts.push({ text: text.slice(token.from, token.to), name: token.name })
    at = token.to
  }
  if (at < text.length) parts.push({ text: text.slice(at), name: null })
  return parts
}
