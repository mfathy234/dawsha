import type { ToolKind } from './types'

export const REMOTE_CHAT_SEND_MAX = 4000
export const REMOTE_CHAT_READ_ONLY = 'Read only. Turn on “Terminal input” for this browser in Dawsha\'s Settings › Remote Access to send messages.'

export type RemoteChatItem =
  | { k: 'you' | 'say'; id: string; text: string }
  | { k: 'tool'; id: string; kind: ToolKind; verb: string; target: string; add?: number; del?: number; failed?: boolean; done: boolean }
  | { k: 'note'; id: string; text: string }
  | { k: 'sum'; id: string; files: number; add: number; del: number }

export type RemoteChatPayload =
  | { status: 'ok'; version: string; earlier: number; items: RemoteChatItem[] }
  | { status: 'unchanged' }
  | { status: 'none' }
  | { status: 'failed'; reason: string }
