import { describe, expect, it } from 'vitest'
import type { ChatItem, ChatMessage, ChatTool } from '../../src/shared/chatLog'
import { buildSessionSummary, promptLine, replyGist, shortPath, SUMMARY_GIST_MAX, SUMMARY_PROMPT_MAX } from '../../src/shared/sessionSummary'

let n = 0
const user = (text: string): ChatMessage => ({ kind: 'message', id: `u${n++}`, role: 'user', text })
const agent = (text: string): ChatMessage => ({ kind: 'message', id: `a${n++}`, role: 'agent', text })
const tool = (patch: Partial<ChatTool>): ChatTool => ({
  kind: 'tool', id: `t${n++}`, activity: 'other', verb: 'Ran', target: '', output: '', outputTruncated: false, done: true, ...patch
})
const edit = (path: string, extra: Partial<ChatTool> = {}): ChatTool => tool({ activity: 'edit', verb: 'Edited', path, ...extra })
const shell = (command: string): ChatTool => tool({ activity: 'shell', target: command, command })

describe('promptLine', () => {
  it('folds whitespace and clips long prompts', () => {
    expect(promptLine('  fix\n\n  the   bug ')).toBe('fix the bug')
    const out = promptLine('word '.repeat(200))
    expect(out.length).toBeLessThanOrEqual(SUMMARY_PROMPT_MAX + 1)
    expect(out.endsWith('…')).toBe(true)
  })
})

describe('replyGist', () => {
  it('takes the first paragraph and at most three sentences', () => {
    expect(replyGist('One. Two. Three. Four.\n\nSecond paragraph.')).toBe('One. Two. Three.')
  })

  it('strips markdown markers and skips a leading code block', () => {
    expect(replyGist('```\ncode\n```\n\n## **Done** with `x`. More.')).toBe('Done with x. More.')
  })

  it('clips a very long sentence at a word', () => {
    const out = replyGist('word '.repeat(400))
    expect(out.length).toBeLessThanOrEqual(SUMMARY_GIST_MAX + 1)
    expect(out.endsWith('…')).toBe(true)
  })

  it('is empty for empty text', () => {
    expect(replyGist('   ')).toBe('')
  })
})

describe('buildSessionSummary', () => {
  it('returns nothing for an empty log', () => {
    expect(buildSessionSummary([])).toEqual({ turns: [], fileCount: 0, commandCount: 0 })
  })

  it('builds one turn per prompt with the final reply as the gist', () => {
    const summary = buildSessionSummary([user('Add a button'), agent('Let me look.'), agent('Added it. It works.'), user('Thanks')])
    expect(summary.turns.map((t) => t.prompt)).toEqual(['Add a button', 'Thanks'])
    expect(summary.turns[0].gist).toBe('Added it. It works.')
    expect(summary.turns[1].gist).toBe('')
  })

  it('collects changed files once per turn and ignores failed or read-only calls', () => {
    const items: ChatItem[] = [
      user('go'),
      edit('/a/b.ts'),
      edit('/a/b.ts'),
      tool({ activity: 'create', path: '/a/new.ts' }),
      edit('/a/bad.ts', { failed: true }),
      tool({ activity: 'read', path: '/a/read.ts' }),
      user('again'),
      edit('/a/b.ts')
    ]
    const summary = buildSessionSummary(items)
    expect(summary.turns[0].files).toEqual(['/a/b.ts', '/a/new.ts'])
    expect(summary.turns[1].files).toEqual(['/a/b.ts'])
    expect(summary.fileCount).toBe(2)
  })

  it('collects shell commands in order and counts them', () => {
    const summary = buildSessionSummary([user('test'), shell('npm test'), shell('git status\nmore'), shell('   ')])
    expect(summary.turns[0].commands).toEqual(['npm test', 'git status more'])
    expect(summary.commandCount).toBe(2)
  })

  it('keeps work that happens before any prompt as a turn with no prompt', () => {
    const summary = buildSessionSummary([agent('Resumed.'), shell('ls')])
    expect(summary.turns).toHaveLength(1)
    expect(summary.turns[0].prompt).toBe('')
    expect(summary.turns[0].commands).toEqual(['ls'])
  })

  it('ignores notices and handles a very long log', () => {
    const items: ChatItem[] = [{ kind: 'notice', id: 'n', notice: 'error', text: 'x' }]
    for (let i = 0; i < 5000; i += 1) items.push(user(`prompt ${i}`), agent(`Reply ${i}.`), edit(`/f/${i % 10}.ts`), shell(`cmd ${i}`))
    const summary = buildSessionSummary(items)
    expect(summary.turns).toHaveLength(5000)
    expect(summary.fileCount).toBe(10)
    expect(summary.commandCount).toBe(5000)
  })
})

describe('shortPath', () => {
  it('keeps the last two parts', () => {
    expect(shortPath('C:\\proj\\src\\a.ts')).toBe('src/a.ts')
    expect(shortPath('/a.ts')).toBe('a.ts')
  })
})
