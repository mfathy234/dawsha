import type { OutlineItem } from '../editorApi'

const MAX_ITEMS = 200

const KIND_OF: Record<number, OutlineItem['kind']> = {
  2: 'class', 3: 'class', 5: 'class', 23: 'class',
  10: 'type', 11: 'type', 26: 'type',
  6: 'function', 9: 'function', 12: 'function',
  14: 'const'
}

interface RawSymbol {
  name?: string
  kind?: number
  range?: { start: { line: number; character: number } }
  selectionRange?: { start: { line: number; character: number } }
  location?: { range: { start: { line: number; character: number } } }
  children?: RawSymbol[]
}

/** The language server's document symbols as outline rows: types, functions and constants, nested by container. */
export function outlineFromSymbols(raw: unknown, offsetAt: (line: number, column: number) => number): OutlineItem[] {
  if (!Array.isArray(raw)) return []
  const out: OutlineItem[] = []
  const walk = (symbols: readonly RawSymbol[], depth: number): void => {
    for (const symbol of symbols) {
      if (out.length >= MAX_ITEMS) return
      const kind = symbol.kind === undefined ? undefined : KIND_OF[symbol.kind]
      const start = symbol.selectionRange?.start ?? symbol.range?.start ?? symbol.location?.range.start
      if (kind && symbol.name && start) out.push({ name: symbol.name, kind, from: offsetAt(start.line + 1, start.character + 1), line: start.line + 1, depth })
      if (symbol.children?.length) walk(symbol.children, kind ? depth + 1 : depth)
    }
  }
  walk(raw as RawSymbol[], 0)
  return out.sort((a, b) => a.from - b.from)
}
