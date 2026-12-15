export type HistorySource = 'you' | 'agent' | 'git' | 'buffer' | 'disk'

export interface HistoryEntry {
  id: string
  at: number
  source: HistorySource
  /** The agent's name for an agent edit, or the author of a commit. */
  by?: string
  label?: string
  text: string
}

export interface HistoryCaps {
  maxEntries: number
  maxAgeMs: number
  maxBytes: number
}

export const DAY_MS = 24 * 60 * 60 * 1000
export const FILE_CAPS: HistoryCaps = { maxEntries: 200, maxAgeMs: 30 * DAY_MS, maxBytes: 8 * 1024 * 1024 }
export const PROJECT_MAX_BYTES = 64 * 1024 * 1024

const sizeOf = (entry: HistoryEntry): number => Buffer.byteLength(entry.text, 'utf8')

/** Keeps the newest entries within the age, count and size caps. The newest entry is always kept. Entries are oldest first. */
export function pruneEntries(entries: readonly HistoryEntry[], now: number, caps: HistoryCaps = FILE_CAPS): HistoryEntry[] {
  const fresh = entries.filter((entry) => now - entry.at <= caps.maxAgeMs)
  const kept = (fresh.length > 0 ? fresh : entries.slice(-1)).slice(-caps.maxEntries)
  let bytes = 0
  const out: HistoryEntry[] = []
  for (let index = kept.length - 1; index >= 0; index--) {
    bytes += sizeOf(kept[index])
    if (bytes > caps.maxBytes && out.length > 0) break
    out.unshift(kept[index])
  }
  return out
}
