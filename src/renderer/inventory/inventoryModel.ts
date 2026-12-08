/** The pure decisions behind the In this chat cards, kept free of the page so they can be tested alone. */
import type { PullEntry } from '../../shared/chatInventory'

/** What Reconnect types into the session. Claude's /mcp menu is interactive, so the person still picks the server. */
export const RECONNECT_COMMAND = '/mcp'

/** Open pull requests first; everything else (merged, closed, only seen) folds under "Earlier". Order is kept. */
export function splitPulls(pulls: readonly PullEntry[]): { live: PullEntry[]; earlier: PullEntry[] } {
  return { live: pulls.filter((pull) => pull.state === 'opened'), earlier: pulls.filter((pull) => pull.state !== 'opened') }
}

/** "2 open" while something is open; the plain number of pull requests when nothing is. */
export function pullsCount(pulls: readonly PullEntry[]): string {
  if (pulls.length === 0) return ''
  const open = splitPulls(pulls).live.length
  return open > 0 ? `${open} open` : String(pulls.length)
}

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR

/** "12 min ago", "2 h ago", "yesterday", "3 d ago"; nothing when the time is unknown. */
export function agoShort(from: number, now: number): string {
  if (from <= 0) return ''
  const elapsed = Math.max(0, now - from)
  if (elapsed < MINUTE) return 'just now'
  if (elapsed < HOUR) return `${Math.floor(elapsed / MINUTE)} min ago`
  if (elapsed < DAY) return `${Math.floor(elapsed / HOUR)} h ago`
  const days = Math.floor(elapsed / DAY)
  return days === 1 ? 'yesterday' : `${days} d ago`
}

/**
 * Types /mcp and Enter into the session through the send-to-session path. A session that refuses it (gone, waiting for
 * an answer, showing a menu) gets its reason shown and nothing is sent. Returns whether the command went in.
 */
export function sendReconnect(paneId: string, send: (paneId: string, text: string) => string | null, tell: (message: string) => void): boolean {
  const refusal = send(paneId, RECONNECT_COMMAND)
  if (refusal) tell(refusal)
  return refusal === null
}
