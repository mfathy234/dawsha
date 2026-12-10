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
