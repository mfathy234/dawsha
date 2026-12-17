import { describe, expect, it } from 'vitest'
import type { ChatItem } from '../../src/shared/chatLog'
import { RELAY_MARK, buildCatchUpText, buildJoinText, changedFiles, countTurns, estimateTokens, formatTokens, isRelayPrompt, renderConversation, switchHint, switchNote } from '../../src/shared/relayText'

const user = (id: string, text: string): ChatItem => ({ kind: 'message', id, role: 'user', text })
const reply = (id: string, text: string, agent: 'claude' | 'codex' = 'claude'): ChatItem => ({ kind: 'message', id, role: 'agent', text, agent })
const tool = (id: string, over: Partial<Extract<ChatItem, { kind: 'tool' }>> = {}): ChatItem => ({ kind: 'tool', id, activity: 'edit', verb: 'Edited', target: 'src/a.ts', output: '', outputTruncated: false, done: true, ...over })

const chat: ChatItem[] = [
  user('u1', 'The login page redirects twice'),
  reply('a1', 'Found it: the guard and the router both push /home.'),
  tool('t1', { path: 'src/guard.ts', target: 'src/guard.ts', added: 4, removed: 9 }),
  tool('t2', { activity: 'shell', verb: 'Ran', target: 'npm test', command: 'npm test', output: 'Tests 24 passed' }),
  user('u2', 'Let me hear another opinion')
]

describe('tokens', () => {
  it('estimates four characters to a token and formats short', () => {
    expect(estimateTokens('abcdefgh')).toBe(2)
    expect(formatTokens(18_400)).toBe('~18k')
    expect(formatTokens(1_240)).toBe('~1.2k')
    expect(formatTokens(340)).toBe('~340')
  })
})

describe('renderConversation', () => {
  it('lists every message, the commands and the files in order', () => {
    const { text, trimmed } = renderConversation(chat, 10_000)
    expect(trimmed).toBe(false)
    expect(text).toContain('[turn 1]\nUser: The login page redirects twice\nClaude: Found it')
    expect(text).toContain('Edited src/guard.ts (+4 -9)')
    expect(text).toContain('Ran npm test')
    expect(text).toContain('Tests 24 passed')
    expect(text).toContain('[turn 2]\nUser: Let me hear another opinion')
  })

  it('over the budget drops the oldest tool output first and says it trimmed', () => {
    const big = (id: string, n: number): ChatItem => tool(id, { activity: 'shell', verb: 'Ran', target: `cmd${n}`, output: `out${n} `.repeat(90) })
    const items = [user('u1', 'go'), big('b1', 1), big('b2', 2), big('b3', 3), reply('a1', 'done')]
    const full = renderConversation(items, 100_000)
    const budget = Math.ceil((full.text.length - 400) / 4)
    const cut = renderConversation(items, budget)
    expect(cut.trimmed).toBe(true)
    expect(cut.text).not.toContain('out1')
    expect(cut.text).toContain('out3')
    expect(cut.text).toContain('Ran cmd1')
    expect(cut.text).toContain('User: go')
  })

  it('never touches the user messages, however small the budget', () => {
    const items = [user('u1', 'first question '.repeat(40)), reply('a1', 'long answer '.repeat(200)), tool('t1', { output: 'x'.repeat(500) }), user('u2', 'second question '.repeat(40))]
    const out = renderConversation(items, 10)
    expect(out.trimmed).toBe(true)
    expect(out.text).toContain('first question '.repeat(40).trim())
    expect(out.text).toContain('second question '.repeat(40).trim())
    expect(out.text).toContain('[shortened]')
    expect(out.text).not.toContain('Edited src/a.ts')
  })

  it('numbers turns from the number it is given', () => {
    expect(renderConversation([user('u', 'x')], 1000, 7).text).toContain('[turn 7]')
  })
})

describe('changedFiles', () => {
  it('lists each edited or created file once, latest last', () => {
    const items = [tool('1', { path: 'a.ts' }), tool('2', { activity: 'create', path: 'b.ts' }), tool('3', { path: 'a.ts' }), tool('4', { activity: 'read', path: 'c.ts' })]
    expect(changedFiles(items)).toEqual(['b.ts', 'a.ts'])
  })
})

describe('buildJoinText', () => {
  it('hands the whole chat to a new agent with the marker first', () => {
    const { text, join } = buildJoinText({ agent: 'codex', project: 'dawsha', items: chat })
    expect(text.startsWith(RELAY_MARK)).toBe(true)
    expect(isRelayPrompt(text)).toBe(true)
    expect(text).toContain('2 turns, answered by Claude')
    expect(text).toContain('Files changed in this chat')
    expect(text).toContain('- src/guard.ts')
    expect(text).toContain('wait for the user')
    expect(join).toEqual({ kind: 'first', turns: 2, tokens: estimateTokens(text), trimmed: false })
  })

  it('puts an unanswered message at the end instead of the waiting line', () => {
    const { text } = buildJoinText({ agent: 'codex', project: 'p', items: chat, pending: 'finish the fix' })
    expect(text).toContain("still unanswered:\nfinish the fix")
    expect(text).not.toContain('wait for the user')
  })

  it('tells the agent when something was trimmed', () => {
    const items = [user('u1', 'go'), tool('t', { activity: 'shell', verb: 'Ran', target: 'x', output: 'y'.repeat(500) }), reply('a', 'ok')]
    const { text, join } = buildJoinText({ agent: 'codex', project: 'p', items, budget: 20 })
    expect(join.trimmed).toBe(true)
    expect(text).toContain('oldest tool output was shortened')
  })
})

describe('buildCatchUpText', () => {
  it('gives a returning agent only what it missed and the files to read again', () => {
    const missed = [user('u3', 'now do codex'), reply('a3', 'a different take', 'codex'), tool('t9', { path: 'src/router.ts', target: 'src/router.ts' })]
    const { text, join } = buildCatchUpText({ agent: 'claude', missed, others: ['codex'], firstTurn: 3 })
    expect(text).toContain('Codex handled 1 turn')
    expect(text).toContain('[turn 3]')
    expect(text).toContain('read them again before editing')
    expect(text).toContain('- src/router.ts')
    expect(text).not.toContain('The login page')
    expect(join).toMatchObject({ kind: 'return', turns: 1, trimmed: false })
  })

  it('says so when nothing was missed', () => {
    const { text, join } = buildCatchUpText({ agent: 'claude', missed: [], others: ['codex'] })
    expect(text).toContain('Nothing was said while you were away')
    expect(join.turns).toBe(0)
  })

  it('counts turns by user messages', () => {
    expect(countTurns(chat)).toBe(2)
  })
})

describe('divider and hints', () => {
  it('describes a first join, a trim and a return', () => {
    expect(switchNote('codex', { kind: 'first', turns: 6, tokens: 18_000, trimmed: false })).toBe('Switched to Codex · got the whole chat: 6 turns, ~18k tokens, nothing trimmed')
    expect(switchNote('codex', { kind: 'first', turns: 1, tokens: 300, trimmed: true })).toContain('1 turn, ~300 tokens, oldest tool output trimmed')
    expect(switchNote('claude', { kind: 'return', turns: 2, tokens: 1200, trimmed: false })).toBe('Switched back to Claude · caught up on 2 turns, ~1.2k tokens, nothing trimmed')
    expect(switchNote('claude', { kind: 'return', turns: 0, tokens: 90, trimmed: false })).toBe('Switched back to Claude · nothing missed')
    expect(switchNote('claude', { kind: 'start', turns: 0, tokens: 0, trimmed: false })).toBe('Claude started the chat')
  })

  it('menu hints', () => {
    expect(switchHint(true, true, 0, 0).text).toBe('active')
    expect(switchHint(true, false, 0, 2).text).toBe('back: catch-up of 2 turns')
    expect(switchHint(true, false, 0, 0).text).toBe('back: nothing missed')
    expect(switchHint(false, false, 19_000, 0).text).toBe('joins: reads ~19k tokens')
  })
})

describe('delivery', () => {
  it('sends a short first join inline and everything else as a file', async () => {
    const { deliveryOf, pointerPrompt, RELAY_INLINE_MAX } = await import('../../src/shared/relayText')
    const small = buildJoinText({ agent: 'codex', project: 'p', items: chat })
    expect(deliveryOf(small)).toBe('inline')
    expect(deliveryOf({ ...small, text: 'x'.repeat(RELAY_INLINE_MAX + 1) })).toBe('file')
    expect(deliveryOf(buildCatchUpText({ agent: 'claude', missed: [], others: ['codex'] }))).toBe('file')
    const line = pointerPrompt({ kind: 'return', turns: 2, tokens: 1200, trimmed: false }, '/tmp/relay/x.md')
    expect(line.startsWith(RELAY_MARK)).toBe(true)
    expect(line).not.toContain('\n')
    expect(line).toContain('"/tmp/relay/x.md"')
    expect(line).toContain('2 turns, ~1.2k tokens')
  })

  it('says so when older messages were not read', () => {
    const { text, join } = buildJoinText({ agent: 'codex', project: 'p', items: chat, earlier: 12 })
    expect(text).toContain('The 12 oldest messages of the chat are not included.')
    expect(join.trimmed).toBe(true)
  })
})
