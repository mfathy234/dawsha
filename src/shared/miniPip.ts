import { moodFor, type CompanionMood } from './companion'
import type { MiniSession } from './miniWindow'

export interface MiniGroups { needs: MiniSession[]; working: MiniSession[]; idle: MiniSession[] }

/** Needs you, Working, and everything else (idle, done, exited), each keeping the list's own order. */
export function miniGroups(sessions: readonly MiniSession[]): MiniGroups {
  return {
    needs: sessions.filter(s => s.state === 'needs'),
    working: sessions.filter(s => s.state === 'working'),
    idle: sessions.filter(s => s.state !== 'needs' && s.state !== 'working')
  }
}

export interface PipSummary {
  headline: string
  detail: string
  /** The session a click on the summary opens, or null when nothing is worth jumping to. */
  paneId: string | null
}

const nameOf = (session: MiniSession): string => session.project || session.title || 'A session'

export function pipSummary(sessions: readonly MiniSession[]): PipSummary {
  const { needs, working, idle } = miniGroups(sessions)
  const finished = idle.find(s => s.state === 'done' && s.fresh)
  const detail = [working.length ? `${working.length} working` : '', idle.length ? `${idle.length} idle` : ''].filter(Boolean).join(' · ')
  if (needs.length) return { headline: needs.length === 1 ? `${nameOf(needs[0])} needs you.` : `${needs.length} sessions need you.`, detail, paneId: needs[0].paneId }
  if (finished) return { headline: `${nameOf(finished)} finished.`, detail, paneId: finished.paneId }
  if (working.length) return { headline: working.length === 1 ? `${nameOf(working[0])} is working.` : `${working.length} sessions working.`, detail: idle.length ? `${idle.length} idle` : '', paneId: working[0].paneId }
  if (sessions.length === 0) return { headline: 'No sessions open.', detail: '', paneId: null }
  return { headline: 'All quiet.', detail, paneId: null }
}

/** Pip's mood for the Mini window, from the same rules as the main companion; a fresh finish shows as done. */
export function miniPipMood(sessions: readonly MiniSession[], lastActiveAt: number, now: number, reacts: boolean): CompanionMood {
  if (!reacts) return 'idle'
  const lasting = moodFor(sessions.map(s => ({ id: s.paneId, busy: s.state === 'working', needsYou: s.state === 'needs' })), lastActiveAt, now)
  return lasting !== 'waiting' && sessions.some(s => s.state === 'done' && s.fresh) ? 'done' : lasting
}

export type TrayPipState = 'needs' | 'working' | 'quiet'

export function trayPipState(needs: number, working: number): TrayPipState {
  return needs > 0 ? 'needs' : working > 0 ? 'working' : 'quiet'
}
