export const looksLikeCurl = (text: string): boolean => /^\s*curl(\.exe)?\s/i.test(text)

export interface SavedName {
  id: string
  collectionId: string
  name: string
}

export type QuickInput = { kind: 'curl'; text: string } | { kind: 'saved'; saved: SavedName } | { kind: 'url'; method: string; url: string } | { kind: 'empty' }

const METHOD_URL = /^(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\s+(\S.*)$/i

export function classifyQuickInput(raw: string, saved: readonly SavedName[], fallbackMethod = 'GET'): QuickInput {
  const text = raw.trim()
  if (text === '') return { kind: 'empty' }
  if (looksLikeCurl(text)) return { kind: 'curl', text }
  const match = METHOD_URL.exec(text)
  if (match) return { kind: 'url', method: match[1].toUpperCase(), url: match[2].trim() }
  const lower = text.toLowerCase()
  const exact = saved.find((entry) => entry.name.toLowerCase() === lower) ?? saved.find((entry) => entry.name.toLowerCase().startsWith(lower))
  if (exact && !/^(https?:\/\/|\{\{|\/)/i.test(text) && !text.includes('.')) return { kind: 'saved', saved: exact }
  return { kind: 'url', method: fallbackMethod, url: text }
}

export function suggestSaved(raw: string, saved: readonly SavedName[], limit = 5): SavedName[] {
  const text = raw.trim().toLowerCase()
  if (text === '' || /^(https?:\/\/|\{\{|\/|curl)/i.test(text)) return []
  return saved.filter((entry) => entry.name.toLowerCase().includes(text)).slice(0, limit)
}
