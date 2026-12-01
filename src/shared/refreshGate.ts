/**
 * Lets a poll start a read only when none is running, so a read slower than the poll still lands. Changing what is
 * read (another session) invalidates the running read: its answer is dropped and a new read may start at once.
 */
export interface RefreshGate {
  /** A token for a new read, or null while one is still running. */
  begin(): number | null
  /** Whether the answer for this token still belongs to what is shown. */
  current(token: number): boolean
  /** The read finished, answered or not. */
  end(token: number): void
  /** What is read has changed: drop the running read. */
  invalidate(): void
}

export function createRefreshGate(): RefreshGate {
  let token = 0
  let busy = false
  return {
    begin() {
      if (busy) return null
      busy = true
      token += 1
      return token
    },
    current: (value) => value === token,
    end(value) {
      if (value === token) busy = false
    },
    invalidate() {
      token += 1
      busy = false
    }
  }
}
