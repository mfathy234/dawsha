import { derivePanes, primaryTab } from './derive'
import { store } from './state'
import { getTerminal } from './terminals'

/** Pastes into the focused session's terminal the way Ctrl+V does (bracketed when the program asks for it). False when no session is focused. */
export function pasteIntoFocusedSession(text: string): boolean {
  const state = store.state
  const view = derivePanes(state).find((candidate) => candidate.pane.id === state.focusedId)
  const tab = view ? primaryTab(view.pane) : null
  const terminal = tab ? getTerminal(tab.id) : undefined
  if (!terminal) return false
  terminal.pasteText(text)
  terminal.focus()
  return true
}
