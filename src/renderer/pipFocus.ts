import { focusActive, holdToast } from '../shared/pip'
import { store } from './state'

const MAX_HELD = 30
let held: Array<() => void> = []

export const focusIsActive = (now = Date.now()): boolean => store.state.settings.companion.enabled && focusActive(store.state.settings.companion.focusUntil, now)

/** Keeps a quiet toast back while the focus timer runs; it is shown again, in order, when the timer ends. */
export function holdIfFocused(kind: 'info' | 'error', source: string | undefined, replay: () => void): boolean {
  if (!holdToast(focusIsActive(), kind, source)) return false
  if (held.length < MAX_HELD) held.push(replay)
  return true
}

export function releaseHeld(): number {
  const run = held
  held = []
  for (const replay of run) replay()
  return run.length
}
