import { agentLabel } from '../agents'
import type { SessionState } from '../sessionState'
import type { TabAgent } from '../types'
import type { Detection } from './types'

export type SignalName = 'Title spinner' | 'Screen rule' | 'Process activity'

export interface StateNote {
  title: string
  signals: SignalName[]
  rule: string
  ruleId: string | null
  matched: string
  when: string
  snippet: { lines: string[]; highlight: number } | null
}

export interface StateNoteInput {
  state: SessionState
  agent: TabAgent
  detection: Detection | null
  screen: string
  title?: string
  since: number
  now: number
}

const STATE_WORD: Record<SessionState, string> = { needs: 'Needs you', working: 'Working', done: 'Done', idle: 'Idle', exited: 'Exited' }

export function formatAge(ms: number): string {
  const seconds = Math.floor(Math.max(0, ms) / 1000)
  if (seconds < 1) return 'just now'
  if (seconds < 60) return `${seconds} s ago`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes} min ago`
  return `${Math.floor(minutes / 60)} h ago`
}

const humanId = (ruleId: string): string => {
  const name = ruleId.split('.').slice(1).join('.').replace(/[_.-]+/g, ' ').trim()
  return name ? name[0].toUpperCase() + name.slice(1) : 'rule'
}

function matchedText(detection: Detection, title: string | undefined): string {
  if (detection.region === 'title') return `The terminal title shows “${(title ?? '').trim()}”. While it keeps changing, Dawsha says Working.`
  const line = detection.evidence && detection.evidence.highlight >= 0 ? detection.evidence.lines[detection.evidence.highlight].trim() : ''
  const where = detection.region.startsWith('bottomLines(') ? `in the last ${detection.region.slice(12, -1)} lines`
    : detection.region === 'afterLastRule' ? 'below the last prompt' : 'in the recent output'
  return line ? `‘${line}’ ${where}` : `The rule matched ${where}.`
}

/** Plain-language account of why a pane shows its state, built from the engine's explainDetection result. */
export function describeState(input: StateNoteInput): StateNote {
  const { state, agent, detection, since, now } = input
  const title = `Why ${STATE_WORD[state]}?`
  const age = formatAge(now - since)
  if (!detection) {
    return { title, signals: ['Process activity'], ruleId: null, rule: `${agentLabel(agent)} · no rule matched`,
      matched: 'No screen rule matched, so the state follows terminal output and the session log.', when: `Since ${age}`, snippet: null }
  }
  const spinner = detection.region === 'title'
  const evidence = !spinner && detection.evidence && detection.evidence.lines.length > 0 ? { lines: detection.evidence.lines, highlight: detection.evidence.highlight } : null
  return {
    title, ruleId: detection.ruleId, signals: [spinner ? 'Title spinner' : 'Screen rule'],
    rule: `${agentLabel(agent)} · ${spinner ? 'title spinner' : humanId(detection.ruleId)}`,
    matched: matchedText(detection, input.title), when: spinner ? 'Checked just now' : `Detected ${age}`, snippet: evidence
  }
}
