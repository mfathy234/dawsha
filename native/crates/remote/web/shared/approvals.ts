export type ApprovalKind = 'command' | 'edit' | 'other'
export type ApprovalRestriction = 'outside-project' | 'config'
export type ApprovalAnswerSource = 'phone' | 'desktop'

export type AllowBlock = ApprovalRestriction | 'truncated' | 'kind' | 'selection'

export interface ApprovalItem {
  id: string
  projectId: string | null
  projectName: string
  agent: string
  title: string
  text: string
  kind: ApprovalKind
  summary: string
  fingerprint: string
  since: number
  restriction: ApprovalRestriction | null
  allowBlock: AllowBlock | null
  canAllow: boolean
}

export interface ApprovalHistoryEntry {
  id: string
  time: number
  allowed: boolean
  summary: string
  kind: ApprovalKind
  agent: string
  projectName: string
  source: ApprovalAnswerSource
  device: string
  reason: boolean
}

export interface ApprovalsPayload {
  items: ApprovalItem[]
  history: ApprovalHistoryEntry[]
  notify: boolean
}

export function waitingLabel(since: number, now: number): string {
  const minutes = Math.floor(Math.max(0, now - since) / 60_000)
  if (minutes < 1) return 'just now'
  if (minutes < 60) return `${minutes}m`
  return `${Math.floor(minutes / 60)}h ${minutes % 60}m`
}
