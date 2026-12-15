import type { GotoHit, GotoIndex, GotoItem } from './index'
import { kindsFor, type GotoKind, type ParsedQuery } from './query'

export interface ResultGroup {
  id: 'recent' | GotoKind
  title: string
  hint: string
  hits: GotoHit[]
}

const TITLES: Record<GotoKind, string> = { type: 'Types', file: 'Files', symbol: 'Symbols', command: 'Commands' }
const ALL_LIMITS: Record<GotoKind, number> = { type: 5, file: 5, symbol: 6, command: 4 }
const TAB_LIMIT = 300
const RECENT_HINT = 'files, symbols and actions you used'

const plain = (item: GotoItem): GotoHit => ({ item, score: 0, nameRanges: [], detailRanges: [] })

/** What the palette lists for a query: recents when nothing is typed, else the best matches of each kind. */
export function buildGroups(index: GotoIndex, query: ParsedQuery, recents: readonly GotoItem[], hints: Partial<Record<GotoKind, string>>): ResultGroup[] {
  if (query.line || (query.prefix === ':' && !query.inFile)) return []
  const groups: ResultGroup[] = []
  if (query.text === '' && query.tab === 'all' && !query.inFile) {
    return recents.length ? [{ id: 'recent', title: 'Recent', hint: RECENT_HINT, hits: recents.map(plain) }] : []
  }
  const single = query.tab !== 'all'
  for (const kind of kindsFor(query.tab)) {
    const limit = single ? TAB_LIMIT : ALL_LIMITS[kind]
    const hits = query.text === '' ? index.first(kind, limit).map(plain) : index.search(kind, query.text, limit)
    if (hits.length) groups.push({ id: kind, title: TITLES[kind], hint: hints[kind] ?? '', hits })
  }
  return groups
}
