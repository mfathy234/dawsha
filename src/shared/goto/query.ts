export type GotoKind = 'file' | 'type' | 'symbol' | 'command'
export type GotoTab = 'all' | 'types' | 'files' | 'symbols' | 'commands'
export type GotoPrefix = '' | '/' | '#' | ':' | '>'

export interface LineTarget { line: number; column: number | null }

export interface ParsedQuery {
  prefix: GotoPrefix
  tab: GotoTab
  /** What is searched for, without the prefix. */
  text: string
  /** Only the symbols of the open file. */
  inFile: boolean
  /** Set for ":26" and ":26:12". */
  line: LineTarget | null
}

export const GOTO_TABS: ReadonlyArray<{ tab: GotoTab; label: string }> = [
  { tab: 'all', label: 'All' }, { tab: 'types', label: 'Types' }, { tab: 'files', label: 'Files' }, { tab: 'symbols', label: 'Symbols' }, { tab: 'commands', label: 'Commands' }
]

const KINDS: Record<GotoTab, GotoKind[]> = {
  all: ['type', 'file', 'symbol', 'command'],
  types: ['type'],
  files: ['file'],
  symbols: ['symbol', 'type'],
  commands: ['command']
}

export const kindsFor = (tab: GotoTab): GotoKind[] => KINDS[tab]

const PREFIX_TAB: Record<'/' | '#' | '>', GotoTab> = { '/': 'files', '#': 'symbols', '>': 'commands' }

export function parseQuery(raw: string, tab: GotoTab): ParsedQuery {
  const text = raw.trimStart()
  const first = text[0]
  if (first === '/' || first === '#' || first === '>') return { prefix: first, tab: PREFIX_TAB[first], text: text.slice(1).trim(), inFile: false, line: null }
  if (first === ':') {
    const rest = text.slice(1).trim()
    const found = /^(\d+)(?:\s*[:,]\s*(\d+))?$/.exec(rest)
    if (found) return { prefix: ':', tab: 'all', text: rest, inFile: false, line: { line: Number(found[1]), column: found[2] ? Math.max(1, Number(found[2])) : null } }
    return { prefix: ':', tab: rest === '' ? 'all' : 'symbols', text: rest, inFile: rest !== '', line: null }
  }
  return { prefix: '', tab, text: text.trim(), inFile: false, line: null }
}
