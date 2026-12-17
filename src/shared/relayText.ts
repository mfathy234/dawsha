import { AGENT_NAMES } from './agents'
import type { ChatItem, ChatMessage, ChatTool } from './chatLog'
import type { RelayJoin } from './relay'
import type { AgentKind } from './types'

/** The first line of every text Dawsha hands an agent in a relay; the thread uses it to tell those messages from the user's own. */
export const RELAY_MARK = '[Dawsha relay]'
/** What an agent is given on joining, in tokens (about four characters each). Far below any agent's window, so a switch never starts a chat full. */
export const RELAY_BUDGET_TOKENS = 30_000
/** A first join up to this size goes in as the agent's first prompt; anything longer is saved to a file the prompt points at. */
export const RELAY_INLINE_MAX = 6000
export const RELAY_OUTPUT_CHARS = 600
export const RELAY_OUTPUT_LINES = 12
export const RELAY_REPLY_HEAD_CHARS = 700
export const RELAY_FILES_MAX = 40

export const estimateTokens = (text: string): number => Math.ceil(text.length / 4)

/** "~18k", "~1.2k", "~340". */
export function formatTokens(tokens: number): string {
  if (tokens < 1000) return `~${Math.max(1, Math.round(tokens / 10) * 10)}`
  const thousands = tokens / 1000
  return `~${thousands < 10 ? Math.round(thousands * 10) / 10 : Math.round(thousands)}k`
}

export const isRelayPrompt = (text: string): boolean => text.trimStart().startsWith(RELAY_MARK)

export interface Turn {
  /** 1-based, counted from the start of the whole chat. */
  number: number
  items: ChatItem[]
}

const isUser = (item: ChatItem): item is ChatMessage => item.kind === 'message' && item.role === 'user'

/** The chat cut at each message of the user. Anything before the first one belongs to no turn. */
export function splitTurns(items: readonly ChatItem[], firstNumber = 1): Turn[] {
  const turns: Turn[] = []
  for (const item of items) {
    if (isUser(item)) turns.push({ number: firstNumber + turns.length, items: [item] })
    else if (turns.length > 0) turns[turns.length - 1].items.push(item)
  }
  return turns
}

export const countTurns = (items: readonly ChatItem[]): number => items.filter(isUser).length

const clip = (text: string, limit: number): string => (text.length > limit ? `${text.slice(0, limit - 3)}...` : text)

function outputOf(tool: ChatTool): string {
  const text = tool.output.trim()
  if (text === '') return ''
  const lines = text.split('\n')
  const head = lines.slice(0, RELAY_OUTPUT_LINES).join('\n')
  const cut = lines.length > RELAY_OUTPUT_LINES || head.length > RELAY_OUTPUT_CHARS
  return `${clip(head, RELAY_OUTPUT_CHARS)}${cut ? '\n...' : ''}`
}

function toolLine(tool: ChatTool, withOutput: boolean): string {
  const change = tool.added || tool.removed ? ` (+${tool.added ?? 0} -${tool.removed ?? 0})` : ''
  const failed = tool.failed ? ' [failed]' : ''
  const head = `  - ${tool.verb} ${clip((tool.command ?? tool.target).replace(/\s+/g, ' '), 200)}${change}${failed}`
  const output = withOutput ? outputOf(tool) : ''
  return output === '' ? head : `${head}\n${output.split('\n').map((line) => `      ${line}`).join('\n')}`
}

type Level = 'full' | 'bare' | 'gone' | 'short'

function nameOf(item: ChatItem, fallback: AgentKind | undefined): string {
  const agent = item.kind === 'notice' ? undefined : item.agent ?? fallback
  return agent ? AGENT_NAMES[agent] : 'Agent'
}

interface Rendered {
  text: string
  /** Tool rows can lose their output and then the row; a long reply can lose its tail. */
  kind: 'user' | 'reply' | 'tool' | 'none'
}

function render(item: ChatItem, level: Level, fallback: AgentKind | undefined): Rendered {
  if (item.kind === 'message') {
    if (item.role === 'user') return { kind: 'user', text: `User: ${item.text.trim()}` }
    const body = level === 'short' ? `${clip(item.text.trim(), RELAY_REPLY_HEAD_CHARS)} [shortened]` : item.text.trim()
    return { kind: 'reply', text: `${nameOf(item, fallback)}: ${body}` }
  }
  if (item.kind === 'tool') return { kind: 'tool', text: level === 'gone' ? '' : toolLine(item, level === 'full') }
  return { kind: 'none', text: '' }
}

export interface Rendering {
  text: string
  tokens: number
  trimmed: boolean
}

/**
 * The conversation as plain text. Over `budget` tokens the oldest tool output goes first, then the oldest tool rows, then the
 * oldest long replies are cut short. The user's messages are never touched.
 */
export function renderConversation(items: readonly ChatItem[], budget: number, firstNumber = 1): Rendering {
  const turns = splitTurns(items, firstNumber)
  const flat = turns.flatMap((turn) => turn.items.map((item) => ({ turn: turn.number, item })))
  const levels: Level[] = flat.map(() => 'full')
  let lastAgent: AgentKind | undefined
  const owners = flat.map(({ item }) => {
    if (item.kind !== 'notice' && item.agent) lastAgent = item.agent
    return lastAgent
  })
  const pieces = flat.map(({ item }, index) => render(item, levels[index], owners[index]))
  const heading = (number: number): string => `[turn ${number}]`
  const total = (): number => {
    let chars = 0
    let previous = 0
    flat.forEach(({ turn }, index) => {
      const piece = pieces[index]
      if (piece.text === '') return
      chars += piece.text.length + 1 + (turn !== previous ? heading(turn).length + 1 : 0)
      previous = turn
    })
    return chars
  }
  const set = (index: number, level: Level): void => {
    levels[index] = level
    pieces[index] = render(flat[index].item, level, owners[index])
  }
  const limit = budget * 4
  let trimmed = false
  const pass = (kind: Rendered['kind'], from: Level, to: Level): void => {
    for (let index = 0; index < flat.length && total() > limit; index += 1) {
      if (pieces[index].kind !== kind || levels[index] !== from) continue
      if (kind === 'reply' && flat[index].item.kind === 'message' && (flat[index].item as ChatMessage).text.length <= RELAY_REPLY_HEAD_CHARS) continue
      if (kind === 'tool' && from === 'full' && outputOf(flat[index].item as ChatTool) === '') continue
      set(index, to)
      trimmed = true
    }
  }
  pass('tool', 'full', 'bare')
  pass('tool', 'bare', 'gone')
  pass('reply', 'full', 'short')
  const lines: string[] = []
  let previous = 0
  flat.forEach(({ turn }, index) => {
    const piece = pieces[index]
    if (piece.text === '') return
    if (turn !== previous) lines.push(heading(turn))
    previous = turn
    lines.push(piece.text)
  })
  const text = lines.join('\n')
  return { text, tokens: estimateTokens(text), trimmed }
}

const FILE_ACTIVITIES: readonly string[] = ['edit', 'create']

/** Files the agents changed in these items, newest last, each once. */
export function changedFiles(items: readonly ChatItem[]): string[] {
  const seen: string[] = []
  for (const item of items) {
    if (item.kind !== 'tool' || !FILE_ACTIVITIES.includes(item.activity) || !item.path) continue
    const at = seen.indexOf(item.path)
    if (at >= 0) seen.splice(at, 1)
    seen.push(item.path)
  }
  return seen
}

function filesBlock(files: readonly string[], heading: string): string {
  if (files.length === 0) return ''
  const shown = files.slice(-RELAY_FILES_MAX)
  const rest = files.length - shown.length
  return `${heading}\n${shown.map((file) => `- ${file}`).join('\n')}${rest > 0 ? `\n- and ${rest} more` : ''}\n\n`
}

const names = (agents: readonly AgentKind[]): string => agents.map((agent) => AGENT_NAMES[agent]).join(', ')

const ENDING = 'Reply with one short line saying you are caught up, then wait for the user.'

export interface JoinInput {
  agent: AgentKind
  project: string
  /** The whole chat so far, merged across agents. */
  items: readonly ChatItem[]
  /** Files that differ from the last commit, when known, on top of the ones seen in the chat. */
  files?: readonly string[]
  /** A message of the user that no agent has answered yet (for example one a usage limit stopped). */
  pending?: string | null
  budget?: number
  /** Messages of the chat older than what was read; they are not in the text. */
  earlier?: number
}

export interface Handover {
  text: string
  join: RelayJoin
}

function dedupe(...lists: (readonly string[] | undefined)[]): string[] {
  const out: string[] = []
  for (const list of lists) for (const file of list ?? []) if (!out.includes(file)) out.push(file)
  return out
}

/** What an agent that has never been in the chat is given: all of it. */
export function buildJoinText(input: JoinInput): Handover {
  const budget = input.budget ?? RELAY_BUDGET_TOKENS
  const turns = countTurns(input.items)
  const body = renderConversation(input.items, budget)
  const authors = dedupe(input.items.flatMap((item) => (item.kind !== 'notice' && item.agent ? [AGENT_NAMES[item.agent]] : [])))
  const files = changedFiles(input.items)
  const head = [
    `${RELAY_MARK} You are joining a chat that is already under way in ${input.project || 'this project'}.`,
    `It has ${turns} turn${turns === 1 ? '' : 's'}${authors.length > 0 ? `, answered by ${authors.join(' and ')}` : ''}. You are now the active agent: the next message from the user is for you.`,
    'Below is the whole conversation: the user\'s messages in full, every answer, and the commands that ran and files that changed. Treat it as your own memory and do not redo finished work.',
    body.trimmed ? 'To fit, the oldest tool output was shortened or left out. The user\'s messages are all intact.' : '',
    input.earlier ? `The ${input.earlier} oldest message${input.earlier === 1 ? '' : 's'} of the chat are not included.` : '',
    '',
    '--- conversation ---',
    body.text,
    '--- end of conversation ---',
    ''
  ].filter((line, index, all) => line !== '' || all[index - 1] !== '')
  const tail = `${filesBlock(dedupe(files, input.files), 'Files changed in this chat (read them before you edit them):')}${input.pending?.trim() ? `The user's last message is still unanswered:\n${input.pending.trim()}` : ENDING}`
  const text = `${head.join('\n')}\n${tail}`
  return { text, join: { kind: 'first', turns, tokens: estimateTokens(text), trimmed: body.trimmed || (input.earlier ?? 0) > 0 } }
}

export interface CatchUpInput {
  agent: AgentKind
  /** The turns this agent has not seen, in order. */
  missed: readonly ChatItem[]
  /** The number of the first missed turn in the whole chat. */
  firstTurn?: number
  /** Who handled them. */
  others: readonly AgentKind[]
  files?: readonly string[]
  pending?: string | null
  budget?: number
}

/** What an agent that comes back is given on top of its own session: the turns it missed and the files to read again. */
export function buildCatchUpText(input: CatchUpInput): Handover {
  const budget = input.budget ?? RELAY_BUDGET_TOKENS
  const turns = countTurns(input.missed)
  const body = renderConversation(input.missed, budget, input.firstTurn ?? 1)
  const files = dedupe(changedFiles(input.missed), input.files)
  const lead = turns === 0
    ? `${RELAY_MARK} You are the active agent again. Nothing was said while you were away.`
    : `${RELAY_MARK} You are the active agent again. While you were away ${names(input.others) || 'another agent'} handled ${turns} turn${turns === 1 ? '' : 's'}, so your own memory of this chat ends before them.`
  const parts = [
    lead,
    body.trimmed ? 'To fit, the oldest tool output was shortened or left out. The user\'s messages are all intact.' : '',
    turns > 0 ? `\n--- what you missed ---\n${body.text}\n--- end ---\n` : '',
    filesBlock(files, 'Files changed while you were away (your memory of them is out of date, so read them again before editing):'),
    input.pending?.trim() ? `The user's last message is still unanswered:\n${input.pending.trim()}` : ENDING
  ]
  const text = parts.filter((part) => part !== '').join('\n').replace(/\n{3,}/g, '\n\n')
  return { text, join: { kind: 'return', turns, tokens: estimateTokens(text), trimmed: body.trimmed } }
}

const size = (join: RelayJoin): string => `${join.turns} turn${join.turns === 1 ? '' : 's'}, ${formatTokens(join.tokens)} tokens`

/** The divider line of the chat after a switch: who took over, what it was given and whether anything was cut. */
export function switchNote(agent: AgentKind, join: RelayJoin): string {
  const name = AGENT_NAMES[agent]
  if (join.kind === 'start') return `${name} started the chat`
  const cut = join.trimmed ? 'oldest tool output trimmed' : 'nothing trimmed'
  if (join.kind === 'first') return `Switched to ${name} · got the whole chat: ${size(join)}, ${cut}`
  return join.turns === 0 ? `Switched back to ${name} · nothing missed` : `Switched back to ${name} · caught up on ${size(join)}, ${cut}`
}

export interface SwitchHint {
  kind: 'active' | 'join' | 'back'
  text: string
}

/** The right-hand hint of an agent in the switch menu, before anything is sent: what switching to it would cost. */
export function switchHint(joined: boolean, active: boolean, tokens: number, missedTurns: number): SwitchHint {
  if (active) return { kind: 'active', text: 'active' }
  if (joined) return { kind: 'back', text: missedTurns === 0 ? 'back: nothing missed' : `back: catch-up of ${missedTurns} turn${missedTurns === 1 ? '' : 's'}` }
  return { kind: 'join', text: `joins: reads ${formatTokens(tokens)} tokens` }
}

export type Delivery = 'inline' | 'file'

/** How a handover reaches the agent: a first join that is short enough is its first prompt, everything else is a file it is told to read. */
export const deliveryOf = (handover: Handover): Delivery => (handover.join.kind === 'first' && handover.text.length <= RELAY_INLINE_MAX ? 'inline' : 'file')

/** The one line an agent is sent when its handover is a file. It starts with the marker so the thread does not show it as the user's. */
export function pointerPrompt(join: RelayJoin, path: string): string {
  const lead = join.kind === 'first' ? 'You are joining a chat that is already under way and you are now the active agent.' : 'You are the active agent again.'
  return `${RELAY_MARK} ${lead} Read the file "${path}" first: it holds ${size(join)} of the chat and ends with what to do next. Then reply with one short line saying you are caught up, and wait for the user.`
}
