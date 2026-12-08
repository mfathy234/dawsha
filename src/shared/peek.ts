import type { PermissionDetail, PermissionOption, PermissionOptionKind } from './permissionPrompt'

export type PeekOrigin = 'sidebar' | 'board' | 'waiting' | 'notification'
export type PeekMode = 'drawer' | 'sheet'

export interface PeekState {
  paneId: string
  mode: PeekMode
  from: string
}

export const PEEK_ORIGIN_LABEL: Record<PeekOrigin, string> = {
  sidebar: 'the sidebar',
  board: 'the Board',
  waiting: 'Waiting on you',
  notification: 'a notification'
}

/** The right drawer is the default; only a Needs you notification gets the centered sheet. */
export function peekRequest(paneId: string, origin: PeekOrigin, enabled: boolean): PeekState | null {
  if (!enabled) return null
  return { paneId, mode: origin === 'notification' ? 'sheet' : 'drawer', from: PEEK_ORIGIN_LABEL[origin] }
}

export interface QuickAnswer {
  number: number
  kind: PermissionOptionKind
  label: string
  title: string
}

const MAX_LABEL = 30

const shorten = (text: string): string => (text.length <= MAX_LABEL ? text : `${text.slice(0, MAX_LABEL - 1).trimEnd()}…`)

/** One button per numbered option the prompt shows, so the answer goes through the approval path as that number. */
export function quickAnswers(detail: PermissionDetail): QuickAnswer[] {
  return detail.options.map((option: PermissionOption) => ({
    number: option.number, kind: option.kind, label: shorten(`${option.number} ${option.label}`), title: option.label
  }))
}
