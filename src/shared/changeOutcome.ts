/**
 * What became of a file that has nothing uncommitted, told from its diff since the session's starting point
 * (git's snapshot when the tab opened): its change was committed, it was created or deleted and committed,
 * it is back as it was, it is gone, or the chat changed it before this tab opened.
 */
export type OutcomeState = 'committed' | 'created' | 'deleted' | 'same' | 'gone' | 'earlier'

export interface FileOutcome {
  path: string
  state: OutcomeState
  /** The diff from the starting point to now; empty when there is nothing to show. */
  diff: string
  added: number
  removed: number
  /** When the starting point was taken; null when there is none to compare with. */
  startedAt: number | null
}

export interface OutcomeInput {
  path: string
  /** The diff since the starting point, or null when it could not be taken. */
  diff: string | null
  exists: boolean
  startedAt: number | null
  /** The last time the chat touched the file, from its log. */
  editedAt?: number
}

export const OUTCOME_LABEL: Record<OutcomeState, string> = {
  committed: 'Committed',
  created: 'Created',
  deleted: 'Deleted',
  same: 'No change',
  gone: 'Gone',
  earlier: 'Before this tab'
}

/** The tones the Changes window's state chips use. */
export const OUTCOME_TONE: Record<OutcomeState, 'mod' | 'new' | 'del' | 'quiet'> = {
  committed: 'mod',
  created: 'new',
  deleted: 'del',
  same: 'quiet',
  gone: 'quiet',
  earlier: 'quiet'
}

export function diffStats(diff: string): { added: number; removed: number } {
  let added = 0
  let removed = 0
  for (const line of diff.split('\n')) {
    if (line.startsWith('+') && !line.startsWith('+++')) added += 1
    else if (line.startsWith('-') && !line.startsWith('---')) removed += 1
  }
  return { added, removed }
}

export function fileOutcome({ path, diff, exists, startedAt, editedAt }: OutcomeInput): FileOutcome {
  const text = diff ?? ''
  const known = diff !== null && startedAt !== null
  const base = { path, diff: text, startedAt: known ? startedAt : null, ...diffStats(text) }
  if (text.trim() !== '') {
    const state = /^deleted file mode/m.test(text) ? 'deleted' : /^new file mode/m.test(text) ? 'created' : 'committed'
    return { ...base, state }
  }
  // Nothing changed since the tab opened, yet the chat changed the file: it did so in an earlier run.
  if (known && editedAt !== undefined && editedAt < (startedAt as number)) return { ...base, state: 'earlier' }
  return { ...base, state: exists ? 'same' : 'gone' }
}

const nameOf = (path: string): string => path.slice(path.lastIndexOf('/') + 1)

export function outcomeText(outcome: FileOutcome, clock: (at: number) => string): string {
  const name = nameOf(outcome.path)
  const at = outcome.startedAt === null ? null : clock(outcome.startedAt)
  switch (outcome.state) {
    case 'committed':
      return `Nothing in ${name} is left uncommitted. This is everything that changed in it since ${at ?? 'the start'}, committed work included.`
    case 'created':
      return `${name} was created and committed since ${at ?? 'the start'}.`
    case 'deleted':
      return `${name} was deleted and the deletion is committed. This is what it held at ${at ?? 'the start'}.`
    case 'earlier':
      return `The chat changed ${name} before this tab opened at ${at}. Nothing in it changed since and nothing is left uncommitted, so that work is committed or was undone.`
    case 'same':
      return at ? `${name} is back as it was at ${at}.` : `${name} has no uncommitted changes.`
    case 'gone':
      return at ? `${name} no longer exists, and git did not hold it at ${at}.` : `${name} no longer exists and has no uncommitted changes.`
  }
}
