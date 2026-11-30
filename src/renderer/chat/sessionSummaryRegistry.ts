import type { SessionSummaryPanel } from './sessionSummaryPanel'

const panels = new Map<string, SessionSummaryPanel>()

/** Panes register their summary panel so the button, the command and the keyboard all reach the same one. */
export function registerSessionSummary(paneId: string, panel: SessionSummaryPanel): void {
  panels.set(paneId, panel)
}

export function unregisterSessionSummary(paneId: string): void {
  panels.delete(paneId)
}

export function toggleSessionSummary(paneId: string): void {
  panels.get(paneId)?.toggle()
}
