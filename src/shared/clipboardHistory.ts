export interface ClipEntry {
  id: string
  text: string
  at: number
  pinned: boolean
}

export type ClipKind = 'URL' | 'JSON' | 'SQL' | 'Command' | 'Path' | 'Text'

export const MAX_CLIPS = 100
export const MAX_CLIP_CHARS = 100_000
export const MAX_TOTAL_CHARS = 1_000_000
export const CLIP_PREVIEW_CHARS = 600

const SECRET_TOKENS: readonly RegExp[] = [
  /^eyJ[\w-]{8,}\.[\w-]{8,}\.[\w-]*$/,
  /^(sk|pk|rk)[-_](live|test|proj|ant)?[-_]?[A-Za-z0-9_-]{16,}$/,
  /^(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}$/,
  /^github_pat_[A-Za-z0-9_]{20,}$/,
  /^xox[abprs]-[A-Za-z0-9-]{10,}$/,
  /^(AKIA|ASIA)[0-9A-Z]{16}$/,
  /^AIza[0-9A-Za-z_-]{30,}$/,
  /^npm_[A-Za-z0-9]{30,}$/,
  /^[A-Fa-f0-9]{40,}$/
]

const SECRET_TEXT: readonly RegExp[] = [
  /-----BEGIN [A-Z ]*PRIVATE KEY-----/,
  /\bBearer\s+[A-Za-z0-9._~+/=-]{16,}/i,
  /(?:password|passwd|pwd|secret|client[_-]?secret|token|api[_-]?key|access[_-]?key|private[_-]?key|authorization)["']?\s*[:=]\s*["']?[^\s"',;]{4,}/i,
  /\b[a-z][a-z0-9+.-]*:\/\/[^/\s:@]+:[^/\s@]+@/i,
  /\b(?:password|pwd|accountkey|sharedaccesskey)\s*=\s*[^;\s]+/i
]

const BASE64ISH = /^[A-Za-z0-9+/_-]{32,}={0,2}$/
const MAX_TOKENS_CHECKED = 400

/** Long runs of mixed letters and digits are keys more often than words; paths and plain words are not. */
const mixedRun = (token: string): boolean => BASE64ISH.test(token) && /[a-z]/.test(token) && /[A-Z]/.test(token) && /\d/.test(token)

/** True when the text looks like a token, key, password or private key, so it is never kept. */
export function looksSecret(text: string): boolean {
  if (SECRET_TEXT.some((pattern) => pattern.test(text))) return true
  const tokens = text.split(/\s+/).filter(Boolean).slice(0, MAX_TOKENS_CHECKED)
  return tokens.some((token) => SECRET_TOKENS.some((pattern) => pattern.test(token)) || mixedRun(token))
}

const SQL_START = /^\s*(select|insert|update|delete|with|create|alter|drop|truncate|explain)\b/i
const COMMAND_START = /^\s*(?:\$\s*)?(npm|npx|pnpm|yarn|git|dotnet|docker|kubectl|node|python3?|pip|cargo|go|make|curl|cd|ls|dir|cat|echo|az|gh|claude|codex|winget|brew|apt|sudo)\b/i

export function clipKind(text: string): ClipKind {
  const value = text.trim()
  if (/^https?:\/\/\S+$/i.test(value)) return 'URL'
  if (/^[[{][\s\S]*[\]}]$/.test(value)) {
    try {
      JSON.parse(value)
      return 'JSON'
    } catch {
      /* not JSON */
    }
  }
  if (SQL_START.test(value) && /\b(from|into|set|table|values|where)\b/i.test(value)) return 'SQL'
  if (!value.includes('\n') && COMMAND_START.test(value)) return 'Command'
  if (!value.includes('\n') && (/^[A-Za-z]:[\\/]/.test(value) || /^(\.{0,2}\/|~\/)[\w./@ -]+$/.test(value))) return 'Path'
  return 'Text'
}

export const clipTotal = (list: readonly ClipEntry[]): number => list.reduce((sum, clip) => sum + clip.text.length, 0)

/** Keeps at most MAX_CLIPS and MAX_TOTAL_CHARS. The oldest unpinned go first, then the oldest pinned. */
export function trimClips(list: readonly ClipEntry[]): ClipEntry[] {
  const ordered = [...list].sort((a, b) => b.at - a.at)
  const keep = new Set(ordered.map((clip) => clip.id))
  let count = ordered.length
  let total = clipTotal(ordered)
  const drop = (pinned: boolean): void => {
    for (let i = ordered.length - 1; i >= 0 && (count > MAX_CLIPS || total > MAX_TOTAL_CHARS); i -= 1) {
      const clip = ordered[i]
      if (clip.pinned !== pinned || !keep.has(clip.id)) continue
      keep.delete(clip.id)
      count -= 1
      total -= clip.text.length
    }
  }
  drop(false)
  drop(true)
  return ordered.filter((clip) => keep.has(clip.id))
}

/** The list with this text copied at `now`. The same text again moves to the top and stays pinned. Empty, huge and secret-looking text is skipped (the same list comes back). */
export function addClip(list: readonly ClipEntry[], text: string, now: number, id: string): readonly ClipEntry[] {
  if (text.trim() === '' || text.length > MAX_CLIP_CHARS || looksSecret(text)) return list
  const same = list.find((clip) => clip.text === text)
  const next = same ? [{ ...same, at: now }, ...list.filter((clip) => clip !== same)] : [{ id, text, at: now, pinned: false }, ...list]
  return trimClips(next)
}

export function searchClips(list: readonly ClipEntry[], query: string, pinnedOnly: boolean): ClipEntry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  return list.filter((clip) => (!pinnedOnly || clip.pinned) && words.every((word) => clip.text.toLowerCase().includes(word)))
}

export const togglePin = (list: readonly ClipEntry[], id: string): ClipEntry[] => list.map((clip) => (clip.id === id ? { ...clip, pinned: !clip.pinned } : clip))

export const removeClip = (list: readonly ClipEntry[], id: string): ClipEntry[] => list.filter((clip) => clip.id !== id)

export const clearUnpinned = (list: readonly ClipEntry[]): ClipEntry[] => list.filter((clip) => clip.pinned)

/** The name of a clip in a confirmation: its first line, cut. */
export function clipName(text: string, max = 40): string {
  const line = text.trim().split('\n')[0].trim()
  return line.length > max ? `${line.slice(0, max - 1)}…` : line
}

export const clipPreview = (text: string, max = CLIP_PREVIEW_CHARS): string => (text.length > max ? `${text.slice(0, max)}…` : text)

export function sanitizeClips(value: unknown): ClipEntry[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const out: ClipEntry[] = []
  for (const item of value) {
    if (typeof item !== 'object' || item === null) continue
    const raw = item as Record<string, unknown>
    if (typeof raw.id !== 'string' || raw.id === '' || seen.has(raw.id) || typeof raw.text !== 'string' || raw.text === '' || raw.text.length > MAX_CLIP_CHARS) continue
    if (typeof raw.at !== 'number' || !Number.isFinite(raw.at) || looksSecret(raw.text)) continue
    seen.add(raw.id)
    out.push({ id: raw.id, text: raw.text, at: raw.at, pinned: raw.pinned === true })
  }
  return trimClips(out)
}
